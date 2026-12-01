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

use core::cell::Cell;
use kernel::ErrorCode;
use kernel::deferred_call::{DeferredCall, DeferredCallClient};
use kernel::hil::crc::{Client, Crc, CrcAlgorithm, CrcOutput};
use kernel::utilities::StaticRef;
use kernel::utilities::cells::OptionalCell;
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

/// Operation whose completion the pending deferred call has to report.
#[derive(Copy, Clone, PartialEq)]
enum State {
    Idle,
    InputDone,
    ComputeDone,
}

pub struct CRC<'a> {
    registers: StaticRef<CrcRegisters>,
    wr_data_byte: StaticRef<WriteOnly<u8>>,
    client: OptionalCell<&'a dyn Client>,
    deferred_call: DeferredCall,
    state: Cell<State>,
    /// Algorithm selected by `set_algorithm`, empty until then.
    algorithm: OptionalCell<CrcAlgorithm>,
    /// Buffer to hand back in `Client::input_done`.
    buffer: OptionalCell<SubSliceMut<'static, u8>>,
    /// Result to hand back in `Client::crc_done`.
    result: OptionalCell<CrcOutput>,
}

impl CRC<'_> {
    pub fn new() -> Self {
        Self {
            registers: CRC_BASE,
            wr_data_byte: CRC_WR_DATA_BYTE,
            client: OptionalCell::empty(),
            deferred_call: DeferredCall::new(),
            state: Cell::new(State::Idle),
            algorithm: OptionalCell::empty(),
            buffer: OptionalCell::empty(),
            result: OptionalCell::empty(),
        }
    }
}

impl<'a> Crc<'a> for CRC<'a> {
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
        if self.state.get() != State::Idle {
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
                // No output post-processing, unlike CRC-CCITT
                // set-up, which does not reverse the input.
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

        if self.state.get() != State::Idle {
            return Err((ErrorCode::BUSY, data));
        }

        for &byte in data.as_slice() {
            self.wr_data_byte.set(byte);
        }

        // The whole window was consumed: an empty window tells the client
        // there is nothing left to resubmit.
        let len = data.len();
        data.slice(len..len);

        self.buffer.set(data);
        self.state.set(State::InputDone);
        self.deferred_call.set();

        Ok(())
    }

    fn compute(&self) -> Result<(), ErrorCode> {
        let Some(algorithm) = self.algorithm.get() else {
            return Err(ErrorCode::RESERVE);
        };

        if self.state.get() != State::Idle {
            return Err(ErrorCode::BUSY);
        }

        // MODE already applies the output post-processing, so SUM holds the
        // final checksum.
        let sum = self.registers.sum_wr_data.get();

        let output = match algorithm {
            CrcAlgorithm::Crc32 => CrcOutput::Crc32(sum),
            CrcAlgorithm::Crc16CCITT => CrcOutput::Crc16CCITT(sum as u16),
            // Never stored by `set_algorithm`.
            CrcAlgorithm::Crc32C => return Err(ErrorCode::NOSUPPORT),
        };

        self.result.set(output);
        self.state.set(State::ComputeDone);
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

impl DeferredCallClient for CRC<'_> {
    fn handle_deferred_call(&self) {
        let state = self.state.get();

        // Back to Idle before calling the client, which may call `input` or
        // `compute` again from within the callback.
        self.state.set(State::Idle);

        match state {
            State::InputDone => {
                if let Some(buffer) = self.buffer.take() {
                    self.client.map(|client| client.input_done(Ok(()), buffer));
                }
            }
            State::ComputeDone => {
                if let Some(output) = self.result.take() {
                    self.client.map(|client| client.crc_done(Ok(output)));
                }
            }
            State::Idle => {}
        }
    }

    fn register(&'static self) {
        self.deferred_call.register(self);
    }
}
