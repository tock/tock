// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Clock-related constants for a particular chip

use core::ops::RangeInclusive;

/// PLL-related constants for a specific chip.
///
/// The default values are the ones of the STM32WL5x in voltage scaling range 1
/// (RM0453, section 7.4.4, and table "PLL characteristics" of the datasheet).
pub trait PllConstants {
    const PLL_VCO_IN_MIN_HZ: u32 = 2_660_000;
    const PLL_VCO_IN_MAX_HZ: u32 = 16_000_000;
    const PLL_VCO_OUT_MIN_HZ: u32 = 96_000_000;
    const PLL_VCO_OUT_MAX_HZ: u32 = 344_000_000;

    const PLL_M_RANGE: RangeInclusive<u8> = 1..=8;
    const PLL_N_RANGE: RangeInclusive<u8> = 6..=127;

    const PLL_P_RANGE: RangeInclusive<u8> = 2..=32;
    const PLL_Q_RANGE: RangeInclusive<u8> = 2..=8;
    const PLL_R_RANGE: RangeInclusive<u8> = 2..=8;

    const PLL_P_MIN_HZ: u32 = 3_000_000;
    const PLL_QR_MIN_HZ: u32 = 12_000_000;
    /// Maximum frequency of all the PLL outputs
    const PLL_OUT_MAX_HZ: u32 = 48_000_000;
}

/// Generic clock constants for a specific chip
pub trait SystemClockConstants {
    /// Maximum allowed APB1 frequency in MHz
    const APB1_FREQUENCY_LIMIT_MHZ: usize;
    /// Maximum allowed APB2 frequency in MHz
    const APB2_FREQUENCY_LIMIT_MHZ: usize;
    /// Maximum allowed APB3 (sub-GHz radio bus) frequency in MHz
    const APB3_FREQUENCY_LIMIT_MHZ: usize;
    /// Maximum allowed system clock frequency in MHz
    const SYS_CLOCK_FREQUENCY_LIMIT_MHZ: usize;
}

/// Clock constants for a specific chip
pub trait ClockConstants: SystemClockConstants + PllConstants {}

impl<T: SystemClockConstants + PllConstants> ClockConstants for T {}
