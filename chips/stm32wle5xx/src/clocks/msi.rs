// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! The clock module for STM32WLE5xx chips.
//!
//! The clock module for STM32WLE5xx chips is highly similar to the
//! one for STM32L4xx chips. This clock implementation provides the
//! minimal functionality required to enable peripherals and configure
//! speeds (as tested for I2C and UART). This is still highly a work
//! in progress and documentation comments here describing the usage
//! will be updated as development continues.

use crate::rcc::{MsiRange, Rcc};

use kernel::ErrorCode;

/// Default MSI frequency in MHz (Range 6 = 4 MHz)
pub const MSI_FREQUENCY_MHZ: usize = 4;

/// Main MSI clock structure
pub struct Msi<'a> {
    rcc: &'a Rcc,
}

impl<'a> Msi<'a> {
    /// Create a new instance of the MSI clock.
    ///
    /// # Parameters
    ///
    /// + rcc: an instance of [crate::rcc]
    ///
    /// # Returns
    ///
    /// An instance of the MSI clock.
    pub(in crate::clocks) fn new(rcc: &'a Rcc) -> Self {
        Self { rcc }
    }

    /// Start the MSI clock.
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::BUSY]\): if enabling the MSI clock took too long. Recall this method to
    /// ensure the MSI clock is running.
    pub fn enable(&self) -> Result<(), ErrorCode> {
        self.rcc.enable_msi_clock();

        for _ in 0..100 {
            if self.rcc.is_ready_msi_clock() {
                return Ok(());
            }
        }

        Err(ErrorCode::BUSY)
    }

    /// Stop the MSI clock.
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::FAIL]\): if the MSI clock is configured as the system clock.
    /// + [Err]\([ErrorCode::BUSY]\): disabling the MSI clock took to long. Retry to ensure it is
    /// not running.
    pub fn disable(&self) -> Result<(), ErrorCode> {
        if self.rcc.is_msi_clock_system_clock() {
            return Err(ErrorCode::FAIL);
        }

        self.rcc.disable_msi_clock();

        for _ in 0..10 {
            if !self.rcc.is_ready_msi_clock() {
                return Ok(());
            }
        }

        Err(ErrorCode::BUSY)
    }

    /// Check whether the MSI clock is enabled or not.
    ///
    /// # Returns
    ///
    /// + [false]: the MSI clock is not enabled
    /// + [true]: the MSI clock is enabled
    pub fn is_enabled(&self) -> bool {
        self.rcc.is_enabled_msi_clock()
    }

    /// Check whether the MSI clock is ready (stable).
    pub fn is_ready(&self) -> bool {
        self.rcc.is_ready_msi_clock()
    }

    /// Select the MSI clock range (`MSIRANGE`) and switch range control to `RCC_CR.MSIRGSEL`.
    pub fn set_range(&self, range: MsiRange) {
        self.rcc.set_msi_range(range);
    }

    /// Return the currently active MSI clock range.
    pub fn get_range(&self) -> MsiRange {
        self.rcc.get_msi_range()
    }

    /// Set the MSI calibration trimming value (`RCC_ICSCR.MSITRIM`).
    pub fn set_calibration_trim(&self, trim: u8) {
        self.rcc.set_msi_trim(trim);
    }

    /// Get the frequency in Hz of the MSI clock.
    pub fn get_frequency_hz(&self) -> Option<usize> {
        if self.is_enabled() {
            Some(self.get_range().frequency_hz())
        } else {
            None
        }
    }

    /// Get the frequency in MHz of the MSI clock.
    ///
    /// # Returns
    ///
    /// + [Some]\(frequency_mhz\): if the MSI clock is enabled and >= 1 MHz.
    /// + [None]: if the MSI clock is disabled or configured below 1 MHz.
    pub fn get_frequency_mhz(&self) -> Option<usize> {
        if self.is_enabled() {
            self.get_range().frequency_mhz()
        } else {
            None
        }
    }
}
