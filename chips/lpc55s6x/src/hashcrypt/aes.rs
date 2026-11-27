// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! AES-128/192/256 in ECB, CBC and CTR modes using the HASH-AES (HASHCRYPT)
//! engine of the LPC55S6x (UM11126, Section 48.12).
//!
//! The engine is shared with the SHA driver in the parent module through
//! [`Engine`]. A `crypt()` holds it for its duration: the key, the IV and the
//! chaining state between calls are kept in software and loaded into the
//! engine at the start of every call. Consequently:
//!
//! - `crypt()` returns `BUSY` while a hash operation is outstanding, or while
//!   a hash has been started (data added) but not yet finished with `run`,
//!   `verify` or `clear_data`, as that hash state only exists in the engine.
//! - Hash operations return `BUSY` while a `crypt()` is in progress.
//!
//! Data is moved by the CPU, one 128-bit block at a time: each block is
//! written to `INDATA` and its result is read back from `DIGEST0..3` when
//! the engine signals `DIGEST`. The engine's AHB bus master is not used, as
//! it can only read input (the output must be read out by the CPU anyway)
//! and may only access SRAM0/SRAMX.
//!
//! A block takes the engine less than 60 cycles, much less than taking an
//! interrupt in Tock, so the driver polls the engine between blocks. The
//! first interrupt (once the engine is ready for data after `crypt()`)
//! starts the polling; it processes up to [`MAX_BLOCKS_PER_INTERRUPT`]
//! blocks and then yields to the rest of the kernel, continuing on the next
//! interrupt. If the engine does not respond within a bounded number of
//! polls, the driver also falls back to waiting for an interrupt.
//!
//! The hardware CTR mode only increments a 16-bit counter, while the Tock
//! HIL treats the whole IV as a 128-bit big-endian counter. CTR mode is
//! therefore implemented by encrypting the counter blocks in ECB mode and
//! XORing the result with the input in software.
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
//! of every `crypt()`, which hides its output registers, and the key cannot
//! be read back from the engine. If the engine reports an error, the
//! processed range of the destination is zeroed, so that a partly encrypted
//! buffer is never handed out as ciphertext.
//!
//! The driver does not panic: buffer accesses are checked, and an
//! inconsistent state ends the operation like an engine error.

use core::cell::Cell;
use kernel::ErrorCode;
use kernel::hil::symmetric_encryption::{self, AES_BLOCK_SIZE, AESCBC, AESCtr, AESECB, AESKeySize};
use kernel::utilities::cells::{MapCell, OptionalCell};
use tock_registers_v0::fields::{Field, FieldValue};
use tock_registers_v0::interfaces::{Readable, Writeable};

use super::{CRYPTCFG, CTRL, Engine, Hashcrypt, INT, Owner, STATUS};

/// Largest supported key, in 32-bit words (AES-256).
const MAX_KEY_WORDS: usize = 8;

const BLOCK_WORDS: usize = AES_BLOCK_SIZE / 4;

/// Maximum number of `STATUS` reads before falling back to an interrupt.
///
/// The engine runs on the CPU clock and takes at most 57 cycles per block
/// (AES-256 decryption, UM11126 Section 48.12.5), and each poll takes
/// several cycles, so this is a generous bound that is only reached if
/// something is wrong.
const POLL_LIMIT: usize = 64;

/// Maximum number of blocks processed per interrupt (1 KiB), to bound the
/// time the rest of the kernel is held up by a large `crypt()`.
const MAX_BLOCKS_PER_INTERRUPT: usize = 64;

/// A block in the format written to and read from the engine.
type Words = [u32; BLOCK_WORDS];

/// Result of polling the engine.
enum Poll {
    Ready,
    Failed,
    Timeout,
}

/// Result of moving blocks through the engine.
enum Progress {
    /// Waiting for an interrupt to continue.
    Pending,
    Done,
    Failed,
}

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
    /// Offset in `dest` of the next block to write to the engine.
    write_pos: usize,
    /// Offset in `dest` of the next result to read from the engine.
    read_pos: usize,
}

impl Operation {
    /// The input block at offset `pos` of `dest`, or `None` if it is outside
    /// the buffers. A separate source holds the range from its start.
    fn input(&self, pos: usize) -> Option<Words> {
        let (buf, offset) = match &self.source {
            Some(source) => (&**source, pos.checked_sub(self.start)?),
            None => (&*self.dest, pos),
        };
        load_block(buf, offset)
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

    /// The `crypt()` in progress, if any. The engine is held for AES exactly
    /// while this is set.
    operation: MapCell<Operation>,
    /// `disable` was called during a `crypt()`: wipe the key state when it
    /// finishes.
    wipe_pending: Cell<bool>,
}

/// A block as the words written to the engine. With SWAPDAT and MSW1ST
/// set, the engine takes the bytes in memory order when each word is loaded
/// little-endian (as the SDK does).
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

/// The block at `offset` of `buf` as engine words, or `None` if it does not
/// fit in `buf`.
fn load_block(buf: &[u8], offset: usize) -> Option<Words> {
    let block = buf.get(offset..)?.first_chunk::<AES_BLOCK_SIZE>()?;
    Some(block_words(block))
}

/// Store a block given as engine words at `offset` of `buf`. Returns `None`
/// if it does not fit in `buf`.
fn store_block(buf: &mut [u8], offset: usize, words: &Words) -> Option<()> {
    let block = buf.get_mut(offset..)?.first_chunk_mut::<AES_BLOCK_SIZE>()?;
    let [w0, w1, w2, w3] = *words;
    let (b0, rest) = block.split_first_chunk_mut::<4>()?;
    let (b1, rest) = rest.split_first_chunk_mut::<4>()?;
    let (b2, b3) = rest.split_first_chunk_mut::<4>()?;
    let b3 = b3.first_chunk_mut::<4>()?;
    *b0 = w0.to_le_bytes();
    *b1 = w1.to_le_bytes();
    *b2 = w2.to_le_bytes();
    *b3 = w3.to_le_bytes();
    Some(())
}

/// Write words (a key or an IV) to `INDATA` and its aliases, so that the
/// engine sees them as one consecutive group (as the SDK does).
fn write_words(engine: &Engine, words: impl IntoIterator<Item = u32>) {
    let regs = engine.registers;
    let mut words = words.into_iter();
    if let Some(first) = words.next() {
        regs.indata.set(first);
    }
    for (alias, word) in regs.alias.iter().zip(words) {
        alias.set(word);
    }
}

/// Write one block to `INDATA` and its aliases.
// Constant indices into the fixed-size register arrays are checked when
// compiling, and avoid the loop of `write_words`.
fn write_block(engine: &Engine, block: &Words) {
    let regs = engine.registers;
    regs.indata.set(block[0]);
    regs.alias[0].set(block[1]);
    regs.alias[1].set(block[2]);
    regs.alias[2].set(block[3]);
}

/// Poll `STATUS` until `flag` is set, for at most [`POLL_LIMIT`] reads.
fn poll(engine: &Engine, flag: Field<u32, STATUS::Register>) -> Poll {
    for _ in 0..POLL_LIMIT {
        let status = engine.registers.status.extract();
        // The key and IV are written before any data, so the engine asking
        // for them means it did not take them (and would treat the data as
        // key or IV).
        let lost_key_or_iv = status.is_set(STATUS::WAITING)
            && (status.is_set(STATUS::NEEDKEY) || status.is_set(STATUS::NEEDIV));
        if status.is_set(STATUS::ERROR) || lost_key_or_iv {
            return Poll::Failed;
        }
        if status.is_set(flag) {
            return Poll::Ready;
        }
    }
    Poll::Timeout
}

/// Wait for `flag` from the interrupt handler instead of polling.
fn wait_interrupt(engine: &Engine, flag: FieldValue<u32, INT::Register>) {
    let regs = engine.registers;
    regs.intenclr.write(INT::WAITING::SET + INT::DIGEST::SET);
    regs.intenset.write(flag + INT::ERROR::SET);
}

impl Aes<'_> {
    pub(super) fn new() -> Self {
        Aes {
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

    fn is_busy(&self) -> bool {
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

    /// Check the arguments of `crypt()`, as required by the HIL.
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
        engine: &Engine,
        source: Option<&'static mut [u8]>,
        dest: &'static mut [u8],
        start: usize,
        stop: usize,
    ) -> Option<(
        Result<(), ErrorCode>,
        Option<&'static mut [u8]>,
        &'static mut [u8],
    )> {
        let checked = if !engine.is_clocked() {
            Err(ErrorCode::OFF)
        } else if self.is_busy() {
            Err(ErrorCode::BUSY)
        } else {
            self.validate(source.as_deref(), dest, start, stop)
                .and_then(|()| engine.claim(Owner::Aes))
        };
        if let Err(e) = checked {
            return Some((Err(e), source, dest));
        }

        self.operation.put(Operation {
            source,
            dest,
            start,
            stop,
            write_pos: start,
            read_pos: start,
        });
        self.start_engine(engine);
        // All blocks are moved from the interrupt handler, so the callback is
        // never issued from within this call. WAITING is level sensitive, so
        // the interrupt fires as soon as the engine is ready for data.
        engine
            .registers
            .intenset
            .write(INT::WAITING::SET + INT::ERROR::SET);
        None
    }

    /// Configure the engine and load the key and, for CBC, the IV.
    fn start_engine(&self, engine: &Engine) {
        let regs = engine.registers;
        let mode = self.mode.get();

        let (aes_mode, decrypt) = match mode {
            Mode::Ecb => (CRYPTCFG::AESMODE::Ecb, !self.encrypting.get()),
            Mode::Cbc => (CRYPTCFG::AESMODE::Cbc, !self.encrypting.get()),
            // CTR is done in software on top of ECB encryption.
            Mode::Ctr => (CRYPTCFG::AESMODE::Ecb, false),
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
        regs.cryptcfg.write(
            aes_mode
                + direction
                + key_size
                + CRYPTCFG::AESSECRET::CLEAR
                + CRYPTCFG::MSW1ST_OUT::SET
                + CRYPTCFG::SWAPKEY::SET
                + CRYPTCFG::SWAPDAT::SET
                + CRYPTCFG::MSW1ST::SET,
        );

        // NEW_HASH must be set before switching from a previous mode,
        // otherwise the new mode does not work correctly.
        regs.ctrl.write(CTRL::NEW_HASH::SET);
        regs.ctrl.write(CTRL::MODE::Aes + CTRL::NEW_HASH::SET);

        // The engine expects the key (NEEDKEY), then for CBC the IV (NEEDIV),
        // and takes them as soon as they are written.
        write_words(engine, self.key.iter().take(key_words).map(Cell::get));
        if mode == Mode::Cbc {
            write_words(engine, block_words(&self.chain.get()));
        }
    }

    /// Move blocks of `op` through the engine, polling it between blocks.
    /// Returns [`Progress::Pending`] after [`MAX_BLOCKS_PER_INTERRUPT`]
    /// blocks, or if the engine does not respond within the polling limit;
    /// an interrupt then continues the operation.
    ///
    /// Each iteration is one step: with a block in the engine, wait for its
    /// result and store it; otherwise wait until the engine takes data and
    /// write the next block. The steps share their calls to the helpers, so
    /// that each helper has a single call site, which the compiler inlines
    /// even when optimizing for size. That matters here: the kernel runs
    /// from flash with prefetch off, where an out-of-line call per block
    /// costs far more than the engine takes for the block.
    fn process(&self, engine: &Engine, op: &mut Operation) -> Progress {
        let mode = self.mode.get();
        let encrypting = self.encrypting.get();
        // CBC chaining value as engine words, and CTR counter.
        let chain_bytes = self.chain.get();
        let mut chain = block_words(&chain_bytes);
        let mut counter = u128::from_be_bytes(chain_bytes);

        let mut blocks = 0;
        let progress = loop {
            let in_engine = op.read_pos < op.write_pos;
            if !in_engine {
                if op.write_pos >= op.stop {
                    break Progress::Done;
                }
                if blocks == MAX_BLOCKS_PER_INTERRUPT {
                    // Let the rest of the kernel run. WAITING is level
                    // sensitive, so the interrupt is taken again right away.
                    wait_interrupt(engine, INT::WAITING::SET);
                    break Progress::Pending;
                }
            }

            // DIGEST is set when the result of the block in the engine is
            // ready. In AES mode, WAITING is only set once the previous
            // result has been read; writing earlier is an overrun error.
            let (flag, interrupt) = if in_engine {
                (STATUS::DIGEST, INT::DIGEST::SET)
            } else {
                (STATUS::WAITING, INT::WAITING::SET)
            };
            match poll(engine, flag) {
                Poll::Ready => {}
                Poll::Failed => break Progress::Failed,
                Poll::Timeout => {
                    wait_interrupt(engine, interrupt);
                    break Progress::Pending;
                }
            }

            // CTR mode XORs the input into the result; the other modes write
            // the input to the engine.
            let pos = if in_engine { op.read_pos } else { op.write_pos };
            let data = if in_engine == (mode == Mode::Ctr) {
                let Some(data) = op.input(pos) else {
                    break Progress::Failed;
                };
                data
            } else {
                [0; BLOCK_WORDS]
            };

            if in_engine {
                // With MSW1ST_OUT set, the words come out in order with the
                // bytes of each word reversed (as the SDK does); swapping
                // them gives words in the same format as the input.
                let digest = &engine.registers.digest;
                let out: Words = [
                    digest[0].get().swap_bytes() ^ data[0],
                    digest[1].get().swap_bytes() ^ data[1],
                    digest[2].get().swap_bytes() ^ data[2],
                    digest[3].get().swap_bytes() ^ data[3],
                ];
                match mode {
                    Mode::Ctr => counter = counter.wrapping_add(1),
                    Mode::Cbc if encrypting => chain = out,
                    Mode::Ecb | Mode::Cbc => {}
                }
                if store_block(op.dest, pos, &out).is_none() {
                    break Progress::Failed;
                }
                op.read_pos += AES_BLOCK_SIZE;
            } else {
                let block = match mode {
                    Mode::Ctr => block_words(&counter.to_be_bytes()),
                    // The ciphertext block is the IV for the next block. It
                    // is saved here because it may be overwritten in place.
                    Mode::Cbc if !encrypting => {
                        chain = data;
                        data
                    }
                    Mode::Ecb | Mode::Cbc => data,
                };
                write_block(engine, &block);
                op.write_pos += AES_BLOCK_SIZE;
                blocks += 1;
            }
        };

        self.chain.set(match mode {
            Mode::Ctr => counter.to_be_bytes(),
            Mode::Cbc => block_bytes(&chain),
            Mode::Ecb => chain_bytes,
        });
        progress
    }

    /// Handle an interrupt while this driver holds the engine.
    pub(super) fn handle_interrupt(&self, engine: &Engine) {
        // The buffers are borrowed once per batch rather than for every
        // block: with the kernel running from flash, per-block overhead
        // costs far more than the engine itself.
        let progress = self
            .operation
            .map(|op| match self.process(engine, op) {
                Progress::Failed => {
                    // Do not hand out a partial result: with in-place
                    // encryption the rest of the range would still be
                    // plaintext.
                    op.clear_output();
                    Progress::Failed
                }
                progress => progress,
            })
            .unwrap_or(Progress::Failed);
        if !matches!(progress, Progress::Pending) {
            self.finish(engine);
        }
    }

    /// Release the engine and return the buffers to the client.
    fn finish(&self, engine: &Engine) {
        engine.disable();
        let op = self.operation.take();
        engine.release(Owner::Aes);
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
        self.aes
            .crypt(&self.engine, source, dest, start_index, stop_index)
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
