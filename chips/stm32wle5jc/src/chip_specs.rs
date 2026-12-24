// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Limits of the STM32WLE5JC

use stm32wlxx::chip_specific::clock_constants::{PllConstants, SystemClockConstants};
use stm32wlxx::chip_specific::flash::{FlashChipSpecific, FlashLatency3};

/// Specifications of the STM32WLE5JC, in voltage scaling range 1
/// (the range selected after a reset).
pub enum Stm32wle5jcSpecs {}

impl PllConstants for Stm32wle5jcSpecs {}

impl SystemClockConstants for Stm32wle5jcSpecs {
    const APB1_FREQUENCY_LIMIT_MHZ: usize = 48;
    const APB2_FREQUENCY_LIMIT_MHZ: usize = 48;
    const APB3_FREQUENCY_LIMIT_MHZ: usize = 48;
    const SYS_CLOCK_FREQUENCY_LIMIT_MHZ: usize = 48;
}

impl FlashChipSpecific for Stm32wle5jcSpecs {
    type FlashLatency = FlashLatency3;

    // Same limits as the STM32WL5x (RM0453, table 12), VCORE range 1
    fn get_number_wait_cycles_based_on_frequency(frequency_mhz: usize) -> FlashLatency3 {
        match frequency_mhz {
            0..=18 => FlashLatency3::Latency0,
            19..=36 => FlashLatency3::Latency1,
            _ => FlashLatency3::Latency2,
        }
    }
}
