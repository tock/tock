// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use stm32wle5xx::chip_specific::clock_constants::{PllConstants, SystemClockConstants};

pub enum Stm32wle5jcSpecs {}

impl PllConstants for Stm32wle5jcSpecs {
    const MIN_FREQ_MHZ: usize = 12;
}

impl SystemClockConstants for Stm32wle5jcSpecs {
    const APB1_FREQUENCY_LIMIT_MHZ: usize = 48;
    const APB2_FREQUENCY_LIMIT_MHZ: usize = 48;
    const SYS_CLOCK_FREQUENCY_LIMIT_MHZ: usize = 48;
}
