// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Flash interface (RM0453, section 4).
//!
//! Only the read latency is implemented. It must be increased before raising the
//! frequency of HCLK3, and can only be decreased after lowering it. This is
//! done by [Clocks](crate::clocks::Clocks).

use core::marker::PhantomData;

use kernel::ErrorCode;
use kernel::utilities::StaticRef;
use tock_registers_v0::interfaces::{ReadWriteable, Readable};
use tock_registers_v0::registers::ReadWrite;
use tock_registers_v0::{register_bitfields, register_structs};

use crate::chip_specific::ChipSpecs as ChipSpecsTrait;
use crate::chip_specific::flash::RegisterToFlashLatency;

register_structs! {
    pub(crate) FlashRegisters {
        /// Access control register
        (0x000 => acr: ReadWrite<u32, ACR::Register>),
        (0x004 => @END),
    }
}

register_bitfields![u32,
    ACR [
        /// Flash user area empty
        EMPTY OFFSET(16) NUMBITS(1) [],
        /// CPU1 program/erase suspend request
        PES OFFSET(15) NUMBITS(1) [],
        /// CPU1 data cache reset
        DCRST OFFSET(12) NUMBITS(1) [],
        /// CPU1 instruction cache reset
        ICRST OFFSET(11) NUMBITS(1) [],
        /// CPU1 data cache enable
        DCEN OFFSET(10) NUMBITS(1) [],
        /// CPU1 instruction cache enable
        ICEN OFFSET(9) NUMBITS(1) [],
        /// CPU1 prefetch enable
        PRFTEN OFFSET(8) NUMBITS(1) [],
        /// Number of wait states
        LATENCY OFFSET(0) NUMBITS(3) []
    ]
];

const FLASH_BASE: StaticRef<FlashRegisters> =
    unsafe { StaticRef::new(0x5800_4000 as *const FlashRegisters) };

pub struct Flash<ChipSpecs> {
    registers: StaticRef<FlashRegisters>,
    _marker: PhantomData<ChipSpecs>,
}

impl<ChipSpecs: ChipSpecsTrait> Flash<ChipSpecs> {
    pub(crate) const fn new() -> Self {
        Self {
            registers: FLASH_BASE,
            _marker: PhantomData,
        }
    }

    /// Create an instance backed by regular memory, for unit tests.
    #[cfg(test)]
    pub(crate) const fn new_for_test(registers: StaticRef<FlashRegisters>) -> Self {
        Self {
            registers,
            _marker: PhantomData,
        }
    }

    /// Get the current number of wait states
    pub fn get_latency(&self) -> ChipSpecs::FlashLatency {
        ChipSpecs::FlashLatency::convert_register_to_enum(self.registers.acr.read(ACR::LATENCY))
    }

    /// Set the number of wait states required by a flash clock (HCLK3) frequency
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::BUSY]\) if the new latency is not taken into account.
    pub(crate) fn set_latency_for_frequency(&self, frequency_hz: usize) -> Result<(), ErrorCode> {
        let latency =
            ChipSpecs::get_number_wait_cycles_based_on_frequency(frequency_hz.div_ceil(1_000_000));
        self.registers.acr.modify(ACR::LATENCY.val(latency.into()));

        for _ in 0..100 {
            if self.get_latency() == latency {
                return Ok(());
            }
        }

        Err(ErrorCode::BUSY)
    }
}
