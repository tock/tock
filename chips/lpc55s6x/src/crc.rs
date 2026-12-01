// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! CRC engine for the LPC55S6x family.
//!
//! See the LPC55S6x User Manual (UM11126), Chapter 46 "CRC engine".
//!
//! The engine supports three fixed polynomials (CRC-CCITT, CRC-16, CRC-32),
//! with optional bit reversal and 1's complement on both the input data and
//! the resulting checksum. Of the HIL algorithms, `Crc32` and `Crc16CCITT`
//! are supported; `Crc32C` is not, as its polynomial is not available.
//!
//! The engine has no interrupt and no DMA request: writes to `WR_DATA`
//! complete in 1-4 cycles and reads of `SUM` stall until the result is
//! valid. Data is therefore fed synchronously, and completion callbacks are
//! issued from a deferred call.
//!
//! Before using this driver, the board must enable the clock and release the
//! reset of the CRC engine with `Clock::start_crc_clock`.

use kernel::ErrorCode;
use kernel::deferred_call::{DeferredCall, DeferredCallClient};
use kernel::hil::crc::{Client, Crc, CrcAlgorithm, CrcOutput};
use kernel::utilities::StaticRef;
use kernel::utilities::cells::{MapCell, OptionalCell};
use kernel::utilities::leasable_buffer::SubSliceMut;
use tock_registers_v0::interfaces::{Readable, Writeable};
use tock_registers_v0::registers::{ReadWrite, WriteOnly};
use tock_registers_v0::{register_bitfields, register_structs};

register_structs! {
    /// CRC engine
    CrcRegisters {
        /// CRC mode register
        (0x000 => mode: ReadWrite<u32, MODE::Register>),
        /// CRC seed register.
        ///
        /// Writing this register loads the seed into `SUM` (with the selected
        /// bit order and complement pre-processing) and cancels any
        /// calculation in progress.
        (0x004 => seed: ReadWrite<u32>),
        /// `SUM` (read-only) and `WR_DATA` (write-only) share this offset.
        ///
        /// - Read: the most recent checksum, with the selected bit order and
        ///   complement post-processing.
        /// - Write: data to feed into the CRC calculation. 8, 16 and 32-bit
        ///   writes are all accepted.
        (0x008 => sum_wr_data: ReadWrite<u32>),
        (0x00C => @END),
    }
}

register_bitfields![u32,
    MODE [
        /// CRC polynomial
        CRC_POLY OFFSET(0) NUMBITS(2) [
            /// x^16 + x^12 + x^5 + 1
            CrcCcitt = 0,
            /// x^16 + x^15 + x^2 + 1
            Crc16 = 1,
            /// x^32 + x^26 + x^23 + x^22 + x^16 + x^12 + x^11 + x^10 + x^8
            /// + x^7 + x^5 + x^4 + x^2 + x + 1
            Crc32 = 2
        ],
        /// Bit order reverse for `WR_DATA` (per byte)
        BIT_RVS_WR OFFSET(2) NUMBITS(1) [],
        /// 1's complement for `WR_DATA`
        CMPL_WR OFFSET(3) NUMBITS(1) [],
        /// Bit order reverse for `SUM`
        BIT_RVS_SUM OFFSET(4) NUMBITS(1) [],
        /// 1's complement for `SUM`
        CMPL_SUM OFFSET(5) NUMBITS(1) []
    ]
];

// ### Safety
//
// 0x4009_5000 is the base address of the CRC engine (UM11126, Table 878),
// and `CrcRegisters` matches its register layout.
const CRC_BASE: StaticRef<CrcRegisters> =
    unsafe { StaticRef::new(0x4009_5000 as *const CrcRegisters) };

/// Byte-wide alias of `WR_DATA` (offset 0x008).
///
/// Byte writes feed exactly one byte to the engine, so input of any length
/// can be processed without padding.
//
// ### Safety
//
// 0x4009_5008 is the `WR_DATA` register of the CRC engine, which accepts
// 8-bit writes (UM11126, Table 882). The alias is write-only, so it cannot
// observe `SUM` through a narrower read.
const CRC_WR_DATA_BYTE: StaticRef<WriteOnly<u8>> =
    unsafe { StaticRef::new(0x4009_5008 as *const WriteOnly<u8>) };

/// Operation that has completed and whose result the pending deferred call
/// has to report to the client.
enum Pending {
    /// `input` consumed the buffer, to be handed back in `input_done`.
    Input(SubSliceMut<'static, u8>),
    /// `compute` read the checksum, to be handed back in `crc_done`.
    Compute(CrcOutput),
}

pub struct CrcEngine<'a> {
    registers: StaticRef<CrcRegisters>,
    wr_data_byte: StaticRef<WriteOnly<u8>>,
    client: OptionalCell<&'a dyn Client>,
    deferred_call: DeferredCall,
    /// Algorithm selected by `set_algorithm`, empty until then.
    algorithm: OptionalCell<CrcAlgorithm>,
    /// Set while a deferred call is pending; the driver is busy until then.
    pending: MapCell<Pending>,
}

impl CrcEngine<'_> {
    pub fn new() -> Self {
        Self {
            registers: CRC_BASE,
            wr_data_byte: CRC_WR_DATA_BYTE,
            client: OptionalCell::empty(),
            deferred_call: DeferredCall::new(),
            algorithm: OptionalCell::empty(),
            pending: MapCell::empty(),
        }
    }
}

impl<'a> Crc<'a> for CrcEngine<'a> {
    fn set_client(&self, client: &'a dyn Client) {
        self.client.set(client);
    }

    fn algorithm_supported(&self, algorithm: CrcAlgorithm) -> bool {
        match algorithm {
            CrcAlgorithm::Crc32 | CrcAlgorithm::Crc16CCITT => true,
            CrcAlgorithm::Crc32C => false,
        }
    }

    fn set_algorithm(&self, algorithm: CrcAlgorithm) -> Result<(), ErrorCode> {
        if self.pending.is_some() {
            return Err(ErrorCode::BUSY);
        }

        // The HIL consumes input bytes LSB first, so BIT_RVS_WR is set for
        // every algorithm. MODE must be written before SEED, as the seed is
        // loaded with the pre-processing selected in MODE. Writing SEED also
        // discards any pending calculation.
        match algorithm {
            CrcAlgorithm::Crc32 => {
                // Reflected output, inverted in hardware (UM11126, 46.7.3).
                self.registers.mode.write(
                    MODE::CRC_POLY::Crc32
                        + MODE::BIT_RVS_WR::SET
                        + MODE::BIT_RVS_SUM::SET
                        + MODE::CMPL_SUM::SET,
                );
                self.registers.seed.set(0xFFFF_FFFF);
            }
            CrcAlgorithm::Crc16CCITT => {
                // Unlike the manual's CRC-CCITT set-up (46.7.1), the input is
                // bit-reversed, as the HIL requires. No output post-processing.
                self.registers
                    .mode
                    .write(MODE::CRC_POLY::CrcCcitt + MODE::BIT_RVS_WR::SET);
                self.registers.seed.set(0x0000_FFFF);
            }
            CrcAlgorithm::Crc32C => return Err(ErrorCode::NOSUPPORT),
        }

        self.algorithm.set(algorithm);

        Ok(())
    }

    fn input(
        &self,
        mut data: SubSliceMut<'static, u8>,
    ) -> Result<(), (ErrorCode, SubSliceMut<'static, u8>)> {
        if self.algorithm.is_none() {
            return Err((ErrorCode::RESERVE, data));
        }

        if self.pending.is_some() {
            return Err((ErrorCode::BUSY, data));
        }

        // Feed whole words where possible:
        // one 32-bit write replaces four byte writes, and the
        // engine consumes it least significant byte first, i.e. in memory
        // order. The remaining 0-3 bytes are fed one at a time.
        let (words, tail) = data.as_slice().as_chunks::<4>();
        for word in words {
            self.registers.sum_wr_data.set(u32::from_le_bytes(*word));
        }
        for &byte in tail {
            self.wr_data_byte.set(byte);
        }

        // The whole window was consumed: an empty window tells the client
        // there is nothing left to resubmit.
        let len = data.len();
        data.slice(len..len);

        self.pending.put(Pending::Input(data));
        self.deferred_call.set();

        Ok(())
    }

    fn compute(&self) -> Result<(), ErrorCode> {
        let Some(algorithm) = self.algorithm.get() else {
            return Err(ErrorCode::RESERVE);
        };

        if self.pending.is_some() {
            return Err(ErrorCode::BUSY);
        }

        // MODE already applies the output post-processing, so SUM holds the
        // final checksum.
        let sum = self.registers.sum_wr_data.get();

        let output = match algorithm {
            CrcAlgorithm::Crc32 => CrcOutput::Crc32(sum),
            // The 16-bit checksum is in the low half of SUM.
            CrcAlgorithm::Crc16CCITT => CrcOutput::Crc16CCITT(sum as u16),
            // Never stored by `set_algorithm`.
            CrcAlgorithm::Crc32C => return Err(ErrorCode::NOSUPPORT),
        };

        self.pending.put(Pending::Compute(output));
        self.deferred_call.set();

        Ok(())
    }

    fn disable(&self) {
        // The engine has no enable bit, and its clock is left running as
        // gating it would require access to SYSCON. Forgetting the algorithm
        // makes `input` and `compute` return RESERVE until `set_algorithm`
        // reprograms the engine. A pending deferred call is left untouched,
        // so the client still gets its buffer or result back.
        self.algorithm.clear();
    }
}

impl DeferredCallClient for CrcEngine<'_> {
    fn handle_deferred_call(&self) {
        // Taking the pending operation makes the driver idle before the
        // client is called, as it may call `input` or `compute` again from
        // within the callback.
        match self.pending.take() {
            Some(Pending::Input(buffer)) => {
                self.client.map(|client| client.input_done(Ok(()), buffer));
            }
            Some(Pending::Compute(output)) => {
                self.client.map(|client| client.crc_done(Ok(output)));
            }
            None => {}
        }
    }

    fn register(&'static self) {
        self.deferred_call.register(self);
    }
}
