// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! AES-128/192/256 in ECB, CBC and CTR modes using the HASH-AES (HASHCRYPT)
//! engine of the LPC55S6x (UM11126, Section 48.12).
//!
//! A `crypt()` only stores its arguments; the work is done from the deferred
//! call of the parent module, in batches of at most [`MAX_BATCH_BLOCKS`]. A
//! batch loads the key and the IV into the engine, runs to completion and
//! disables the engine again, so AES never holds the engine between events.
//! Everything that has to survive a batch (key, chaining value, position) is
//! kept in software. While a hash is in the engine, the operation waits; see
//! the parent module for how the two share the engine.
//!
//! ## Moving the data
//!
//! Within a batch the engine fetches the input itself as AHB bus master if it
//! can (see [`can_master`]), which lets it start on the next block
//! while the CPU stores the previous result. Otherwise the CPU writes the
//! input to `INDATA`. The bus master cannot write results, so the CPU always
//! polls for them and reads them out.
//!
//! Only software-provided (user) keys are supported; the PUF secret key bus
//! is not used.
//!
//! ## Key and data hygiene
//!
//! The key is kept in RAM between calls (the engine forgets it whenever it is
//! used for SHA), one word per cell so that it is never copied as a whole.
//! [`disable`](symmetric_encryption::AES::disable) wipes the key, the IV and
//! the chaining state; if a `crypt()` is in progress, they are wiped when it
//! finishes, before the client is called. The engine is disabled at the end
//! of every batch, which hides its output registers, and the key cannot
//! be read back from the engine. If the engine reports an error, the
//! processed range of the destination is zeroed, so that a partly encrypted
//! buffer is never handed out as ciphertext.

use core::cell::Cell;
use cortexm33::dma_fence::CortexMDmaFence;
use kernel::ErrorCode;
use kernel::hil::symmetric_encryption::{self, AES_BLOCK_SIZE, AESCBC, AESCtr, AESECB, AESKeySize};
use kernel::platform::dma_fence::DmaFence;
use kernel::utilities::cells::{MapCell, OptionalCell};
use tock_registers_v0::fields::Field;
use tock_registers_v0::interfaces::{Readable, Writeable};

use super::{CRYPTCFG, CTRL, Hashcrypt, HashcryptRegisters, STATUS, can_master};

/// Largest supported key, in 32-bit words (AES-256).
const MAX_KEY_WORDS: usize = 8;

const BLOCK_WORDS: usize = AES_BLOCK_SIZE / 4;

/// Maximum number of `STATUS` reads to wait for the engine.
///
/// The engine runs on the CPU clock and takes at most 57 cycles per block
/// (AES-256 decryption, UM11126 Section 48.12.5), so this generous bound is
/// only reached if something is wrong.
const POLL_LIMIT: usize = 1024;

/// Maximum number of blocks processed per deferred call (1 KiB), to bound the
/// time the rest of the kernel is held up by a large `crypt()`.
const MAX_BATCH_BLOCKS: usize = 64;

/// A block in the format written to and read from the engine.
type Words = [u32; BLOCK_WORDS];

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ecb,
    Cbc,
    Ctr,
}

/// A `crypt()` in progress.
struct Operation {
    source: Option<&'static mut [u8]>,
    dest: &'static mut [u8],
    /// Range of `dest` being processed.
    start: usize,
    stop: usize,
    /// Offset in `dest` of the next block to process. The operation is
    /// finished when this reaches `stop`.
    pos: usize,
}

impl Operation {
    /// Whether all blocks have been processed.
    fn is_finished(&self) -> bool {
        self.pos >= self.stop
    }

    /// The input for `start..stop` of `dest`. A separate source holds the
    /// input from `self.start`. Fails if the range is outside the buffers.
    fn input(&self, start: usize, stop: usize) -> Result<&[u8], ErrorCode> {
        match &self.source {
            Some(source) => start
                .checked_sub(self.start)
                .zip(stop.checked_sub(self.start))
                .and_then(|(start, stop)| source.get(start..stop)),
            None => self.dest.get(start..stop),
        }
        .ok_or(ErrorCode::FAIL)
    }

    /// Zero the processed range of `dest`.
    fn clear_output(&mut self) {
        if let Some(range) = self.dest.get_mut(self.start..self.stop) {
            range.fill(0);
        }
    }
}

/// The AES driver of the HASHCRYPT engine.
pub(super) struct Aes<'a> {
    fence: CortexMDmaFence,
    client: OptionalCell<&'a dyn symmetric_encryption::Client<'a>>,

    mode: Cell<Mode>,
    encrypting: Cell<bool>,

    /// The key, as the words written to the engine. One cell per word, so
    /// that the key is never copied as a whole and can be wiped in place.
    key: [Cell<u32>; MAX_KEY_WORDS],
    /// Number of words in `key`, or 0 if no key has been set.
    key_words: Cell<usize>,
    /// IV (CBC) or initial counter block (CTR) of a message.
    iv: Cell<[u8; AES_BLOCK_SIZE]>,
    /// IV for the next block of the current message: the previous ciphertext
    /// block (CBC) or the next counter block (CTR).
    chain: Cell<[u8; AES_BLOCK_SIZE]>,

    /// The `crypt()` in progress or waiting for the engine, if any.
    operation: MapCell<Operation>,
    /// `disable` was called during a `crypt()`: wipe the key state when it
    /// finishes.
    wipe_pending: Cell<bool>,
}

/// A block as the words written to the engine. With SWAPDAT and MSW1ST
/// set, the engine takes the bytes in memory order when each word is loaded
/// little-endian.
fn block_words(block: &[u8; AES_BLOCK_SIZE]) -> Words {
    // Word `i` is bytes `4i..4i + 4` as a little-endian number, which is
    // bits `32i..32i + 32` of the whole block read as a little-endian
    // number. Going through `u128` avoids a loop, which the size-optimized
    // build does not unroll.
    let block = u128::from_le_bytes(*block);
    [
        block as u32,
        (block >> 32) as u32,
        (block >> 64) as u32,
        (block >> 96) as u32,
    ]
}

/// The bytes of a block given as engine words; the inverse of
/// [`block_words`].
fn block_bytes(words: &Words) -> [u8; AES_BLOCK_SIZE] {
    let [w0, w1, w2, w3] = *words;
    (u128::from(w0) | (u128::from(w1) << 32) | (u128::from(w2) << 64) | (u128::from(w3) << 96))
        .to_le_bytes()
}

/// Store a block given as engine words at `offset` of `buf`. Fails if it does
/// not fit in `buf`.
fn store_block(buf: &mut [u8], offset: usize, words: &Words) -> Result<(), ErrorCode> {
    let block = buf
        .get_mut(offset..)
        .and_then(|buf| buf.first_chunk_mut::<AES_BLOCK_SIZE>())
        .ok_or(ErrorCode::FAIL)?;
    *block = block_bytes(words);
    Ok(())
}

/// Write the key to `INDATA` and its aliases, so that the engine sees it as
/// one consecutive group.
fn write_key(regs: &HashcryptRegisters, key: &[Cell<u32>]) {
    let Some((first, rest)) = key.split_first() else {
        return;
    };
    regs.indata.set(first.get());
    for (alias, word) in regs.alias.iter().zip(rest) {
        alias.set(word.get());
    }
}

/// Write one block (data or an IV) to `INDATA` and its aliases.
// Destructuring the fixed-size arrays avoids both indexing and the loop of
// `write_key`.
fn write_block(regs: &HashcryptRegisters, block: &Words) {
    let [w0, w1, w2, w3] = *block;
    let [alias0, alias1, alias2, ..] = &regs.alias;
    regs.indata.set(w0);
    alias0.set(w1);
    alias1.set(w2);
    alias2.set(w3);
}

/// Poll `STATUS` until `flag` is set. Fails if the engine reports an error or
/// does not respond.
fn poll(regs: &HashcryptRegisters, flag: Field<u32, STATUS::Register>) -> Result<(), ErrorCode> {
    for _ in 0..POLL_LIMIT {
        let status = regs.status.extract();
        if status.is_set(STATUS::ERROR) {
            return Err(ErrorCode::FAIL);
        }
        if status.is_set(flag) {
            return Ok(());
        }
    }
    Err(ErrorCode::FAIL)
}

/// Read the result of a block, which also makes room for the next one.
fn read_output(regs: &HashcryptRegisters) -> Words {
    // With MSW1ST_OUT set, the words come out in order with the bytes of each
    // word reversed; swapping them gives words in the same format as the
    // input.
    let [d0, d1, d2, d3, ..] = &regs.digest;
    [
        d0.get().swap_bytes(),
        d1.get().swap_bytes(),
        d2.get().swap_bytes(),
        d3.get().swap_bytes(),
    ]
}

impl Aes<'_> {
    pub(super) fn new(fence: CortexMDmaFence) -> Self {
        Aes {
            fence,
            client: OptionalCell::empty(),
            mode: Cell::new(Mode::Ecb),
            encrypting: Cell::new(true),
            key: [const { Cell::new(0) }; MAX_KEY_WORDS],
            key_words: Cell::new(0),
            iv: Cell::new([0; AES_BLOCK_SIZE]),
            chain: Cell::new([0; AES_BLOCK_SIZE]),
            operation: MapCell::empty(),
            wipe_pending: Cell::new(false),
        }
    }

    /// Whether a `crypt()` is in progress or waiting for the engine.
    pub(super) fn is_busy(&self) -> bool {
        self.operation.is_some()
    }

    /// Forget the key, the IV and the chaining state.
    fn wipe(&self) {
        for word in &self.key {
            word.set(0);
        }
        self.key_words.set(0);
        self.iv.set([0; AES_BLOCK_SIZE]);
        self.chain.set([0; AES_BLOCK_SIZE]);
        self.wipe_pending.set(false);
    }

    fn disable(&self) {
        if self.is_busy() {
            self.wipe_pending.set(true);
        } else {
            self.wipe();
        }
    }

    fn set_mode(&self, mode: Mode, encrypting: bool) -> Result<(), ErrorCode> {
        if self.is_busy() {
            return Err(ErrorCode::BUSY);
        }
        self.mode.set(mode);
        self.encrypting.set(encrypting);
        Ok(())
    }

    /// Set a key of `expected_len` bytes.
    fn set_key(&self, key: &[u8], expected_len: usize) -> Result<(), ErrorCode> {
        if key.len() != expected_len || !matches!(key.len(), 16 | 24 | 32) {
            return Err(ErrorCode::INVAL);
        }
        if self.is_busy() {
            return Err(ErrorCode::BUSY);
        }
        // With SWAPKEY and MSW1ST set, the engine takes the key bytes in
        // memory order when each word is loaded little-endian. Words beyond
        // the key are cleared, so no part of a longer previous key remains.
        let mut bytes = key.as_chunks::<4>().0.iter();
        for word in &self.key {
            word.set(bytes.next().map_or(0, |b| u32::from_le_bytes(*b)));
        }
        self.key_words.set(key.len() / 4);
        Ok(())
    }

    fn set_iv(&self, iv: &[u8]) -> Result<(), ErrorCode> {
        let iv: [u8; AES_BLOCK_SIZE] = iv.try_into().map_err(|_| ErrorCode::INVAL)?;
        if self.is_busy() {
            return Err(ErrorCode::BUSY);
        }
        self.iv.set(iv);
        self.chain.set(iv);
        Ok(())
    }

    fn start_message(&self) {
        if !self.is_busy() {
            self.chain.set(self.iv.get());
        }
    }

    /// Check the arguments that will be passed to the `crypt()` function
    fn validate(
        &self,
        source: Option<&[u8]>,
        dest: &[u8],
        start: usize,
        stop: usize,
    ) -> Result<(), ErrorCode> {
        let len = stop
            .checked_sub(start)
            .filter(|&len| len > 0 && len.is_multiple_of(AES_BLOCK_SIZE))
            .ok_or(ErrorCode::INVAL)?;
        let source_fits = source.is_none_or(|source| source.len() == len);
        if stop > dest.len() || !source_fits || self.key_words.get() == 0 {
            return Err(ErrorCode::INVAL);
        }
        Ok(())
    }

    fn crypt(
        &self,
        source: Option<&'static mut [u8]>,
        dest: &'static mut [u8],
        start: usize,
        stop: usize,
    ) -> Option<(
        Result<(), ErrorCode>,
        Option<&'static mut [u8]>,
        &'static mut [u8],
    )> {
        let checked = if self.is_busy() {
            Err(ErrorCode::BUSY)
        } else {
            self.validate(source.as_deref(), dest, start, stop)
        };
        if let Err(e) = checked {
            return Some((Err(e), source, dest));
        }

        self.operation.put(Operation {
            source,
            dest,
            start,
            stop,
            pos: start,
        });
        None
    }

    /// Configure the engine and load the key and, for CBC and CTR, the IV.
    fn start_engine(&self, regs: &HashcryptRegisters) {
        let mode = self.mode.get();

        let (aes_mode, decrypt) = match mode {
            Mode::Ecb => (CRYPTCFG::AESMODE::Ecb, !self.encrypting.get()),
            Mode::Cbc => (CRYPTCFG::AESMODE::Cbc, !self.encrypting.get()),
            // CTR uses the encryption direction both ways.
            Mode::Ctr => (CRYPTCFG::AESMODE::Ctr, false),
        };
        let direction = if decrypt {
            CRYPTCFG::AESDECRYPT::Decrypt
        } else {
            CRYPTCFG::AESDECRYPT::Encrypt
        };
        let key_words = self.key_words.get();
        let key_size = match key_words {
            4 => CRYPTCFG::AESKEYSZ::Bits128,
            6 => CRYPTCFG::AESKEYSZ::Bits192,
            _ => CRYPTCFG::AESKEYSZ::Bits256,
        };
        // AESCTRPOS 0 puts the counter in the last halfword of the IV, which is
        // loaded most significant word first.
        regs.cryptcfg.write(
            aes_mode
                + direction
                + key_size
                + CRYPTCFG::AESSECRET::CLEAR
                + CRYPTCFG::AESCTRPOS.val(0)
                + CRYPTCFG::MSW1ST_OUT::SET
                + CRYPTCFG::SWAPKEY::SET
                + CRYPTCFG::SWAPDAT::SET
                + CRYPTCFG::MSW1ST::SET,
        );

        // NEW_HASH must be set before switching from a previous mode,
        // otherwise the new mode does not work correctly.
        regs.ctrl.write(CTRL::NEW_HASH::SET);
        regs.ctrl.write(CTRL::MODE::Aes + CTRL::NEW_HASH::SET);

        // The engine expects the key (NEEDKEY), then the IV (NEEDIV),
        // and takes them as soon as they are written.
        // `key_words` is at most `MAX_KEY_WORDS`, so the key is always found.
        if let Some(key) = self.key.get(..key_words) {
            write_key(regs, key);
        }
        if mode != Mode::Ecb {
            write_block(regs, &block_words(&self.chain.get()));
        }
    }

    /// Run the next batch of `op`. Fails if the engine does.
    ///
    /// The engine does the chaining, so the loop is the same for all modes;
    /// only the chaining value for the next batch depends on the mode.
    fn process(&self, regs: &HashcryptRegisters, op: &mut Operation) -> Result<(), ErrorCode> {
        let mode = self.mode.get();
        let chain = self.chain.get();
        let mut blocks = core::cmp::min((op.stop - op.pos) / AES_BLOCK_SIZE, MAX_BATCH_BLOCKS);
        if mode == Mode::Ctr {
            // The engine only increments the low 16 bits of the counter. End
            // the batch where they wrap; the carry is done in software below.
            let counter = usize::from(u128::from_be_bytes(chain) as u16);
            blocks = core::cmp::min(blocks, 0x1_0000 - counter);
        }
        let end = op.pos + blocks * AES_BLOCK_SIZE;

        let input = op.input(op.pos, end)?;
        // The last ciphertext block is the IV for the next batch in CBC
        // decryption. Save it, as it may be overwritten in place.
        let last_input = *input
            .last_chunk::<AES_BLOCK_SIZE>()
            .ok_or(ErrorCode::FAIL)?;

        self.start_engine(regs);
        let master = can_master(input);
        if master {
            poll(regs, STATUS::WAITING)?;
            // In AES mode, COUNT is in 128-bit blocks. The engine reads each
            // block before signalling its result, so decrypting or encrypting
            // in place never overwrites input that is still needed.
            //
            // Make the contents of the buffer visible to the engine before the
            // MMIO write that starts it. The engine only reads the buffer.
            self.fence.release(core::ptr::slice_from_raw_parts_mut(
                input.as_ptr().cast_mut(),
                input.len(),
            ));
            regs.start_master(input.as_ptr().addr(), blocks);
        }

        // Each round feeds a block, then stores the result of the previous
        // one while the engine is working.
        let mut output: Option<Words> = None;
        let mut pos = op.pos;
        loop {
            if pos < end && !master {
                let block = op
                    .input(pos, pos + AES_BLOCK_SIZE)?
                    .first_chunk()
                    .ok_or(ErrorCode::FAIL)?;
                let words = block_words(block);
                poll(regs, STATUS::WAITING)?;
                write_block(regs, &words);
            }
            if let Some(words) = output {
                store_block(op.dest, pos - AES_BLOCK_SIZE, &words)?;
            }
            if pos >= end {
                break;
            }
            poll(regs, STATUS::DIGEST)?;
            output = Some(read_output(regs));
            pos += AES_BLOCK_SIZE;
        }

        self.chain.set(match mode {
            Mode::Ecb => chain,
            Mode::Ctr => u128::from_be_bytes(chain)
                .wrapping_add(blocks as u128)
                .to_be_bytes(),
            Mode::Cbc if self.encrypting.get() => *op
                .dest
                .get(..end)
                .and_then(|dest| dest.last_chunk())
                .ok_or(ErrorCode::FAIL)?,
            Mode::Cbc => last_input,
        });
        op.pos = end;
        Ok(())
    }

    /// Run one batch of the operation in progress, if any, and return whether
    /// nothing is left to process. No hash may be in the engine. Does not
    /// issue callbacks.
    pub(super) fn advance(&self, regs: &HashcryptRegisters) -> bool {
        self.operation.map_or(true, |op| {
            if !op.is_finished() {
                let result = self.process(regs, op);
                regs.disable();
                if result.is_err() {
                    // Do not hand out a partial result: with in-place
                    // encryption the rest of the range would still be
                    // plaintext.
                    op.clear_output();
                    op.pos = op.stop;
                }
            }
            op.is_finished()
        })
    }

    /// Continue the operation in progress, if any, and issue its callback
    /// once it is finished. Must be called from the deferred call. Returns
    /// whether it has to be called again; it does not while a hash is in the
    /// engine, as the end of the hash schedules the deferred call.
    pub(super) fn service(&self, regs: &HashcryptRegisters) -> bool {
        if !self.operation.map_or(true, |op| op.is_finished()) {
            if regs.is_hashing() {
                return false;
            }
            if !self.advance(regs) {
                return true;
            }
        }
        self.finish();
        false
    }

    /// Return the buffers of the finished operation, if any, to the client.
    fn finish(&self) {
        let op = self.operation.take();
        // Wipe before the callback, which may already set a new key.
        if self.wipe_pending.get() {
            self.wipe();
        }
        if let Some(op) = op {
            self.client
                .map(move |client| client.crypt_done(op.source, op.dest));
        }
    }
}

impl<'a, K: AESKeySize> symmetric_encryption::AES<'a, K> for Hashcrypt<'a> {
    /// The engine is enabled by the board with `Clock::start_hashcrypt_clock`
    /// and shared with the SHA driver, so this does nothing.
    fn enable(&self) {}

    /// Wipe the key, the IV and the chaining state. The engine itself is
    /// shared with the SHA driver and is only active during `crypt()`; if one
    /// is in progress, it completes and the state is wiped when it finishes.
    fn disable(&self) {
        self.aes.disable();
    }

    fn set_client(&'a self, client: &'a dyn symmetric_encryption::Client<'a>) {
        self.aes.client.set(client);
    }

    fn set_key(&self, key: &[u8]) -> Result<(), ErrorCode> {
        self.aes.set_key(key, K::LENGTH)
    }

    fn set_iv(&self, iv: &[u8]) -> Result<(), ErrorCode> {
        self.aes.set_iv(iv)
    }

    fn start_message(&self) {
        self.aes.start_message();
    }

    fn crypt(
        &self,
        source: Option<&'static mut [u8]>,
        dest: &'static mut [u8],
        start_index: usize,
        stop_index: usize,
    ) -> Option<(
        Result<(), ErrorCode>,
        Option<&'static mut [u8]>,
        &'static mut [u8],
    )> {
        if !self.clocks.is_hashcrypt_clock_enabled() {
            return Some((Err(ErrorCode::OFF), source, dest));
        }
        let rejected = self.aes.crypt(source, dest, start_index, stop_index);
        if rejected.is_none() {
            self.deferred_call.set();
        }
        rejected
    }
}

impl AESECB for Hashcrypt<'_> {
    fn set_mode_aesecb(&self, encrypting: bool) -> Result<(), ErrorCode> {
        self.aes.set_mode(Mode::Ecb, encrypting)
    }
}

impl AESCBC for Hashcrypt<'_> {
    fn set_mode_aescbc(&self, encrypting: bool) -> Result<(), ErrorCode> {
        self.aes.set_mode(Mode::Cbc, encrypting)
    }
}

impl AESCtr for Hashcrypt<'_> {
    fn set_mode_aesctr(&self, encrypting: bool) -> Result<(), ErrorCode> {
        // Encryption and decryption are the same operation in CTR mode.
        self.aes.set_mode(Mode::Ctr, encrypting)
    }
}
