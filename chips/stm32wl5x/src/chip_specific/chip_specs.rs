// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Trait that encompasses chip specifications

use crate::chip_specific::clock_constants::{ClockConstants, PllConstants, SystemClockConstants};
use crate::chip_specific::flash::{FlashChipSpecific, FlashLatency3};

pub trait ChipSpecs: ClockConstants + FlashChipSpecific {}

impl<T: ClockConstants + FlashChipSpecific> ChipSpecs for T {}

/// Specifications shared by the STM32WL55xx and STM32WL54xx, in voltage scaling
/// range 1 (the range selected after a reset).
pub enum Stm32wl5xSpecs {}

impl PllConstants for Stm32wl5xSpecs {}

impl SystemClockConstants for Stm32wl5xSpecs {
    const APB1_FREQUENCY_LIMIT_MHZ: usize = 48;
    const APB2_FREQUENCY_LIMIT_MHZ: usize = 48;
    const APB3_FREQUENCY_LIMIT_MHZ: usize = 48;
    const SYS_CLOCK_FREQUENCY_LIMIT_MHZ: usize = 48;
}

impl FlashChipSpecific for Stm32wl5xSpecs {
    type FlashLatency = FlashLatency3;

    // Table 12 of RM0453, VCORE range 1
    fn get_number_wait_cycles_based_on_frequency(frequency_mhz: usize) -> FlashLatency3 {
        match frequency_mhz {
            0..=18 => FlashLatency3::Latency0,
            19..=36 => FlashLatency3::Latency1,
            _ => FlashLatency3::Latency2,
        }
    }
}
