// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! MSI (multi-speed internal) clock driver for the STM32WL5x family. [^doc_ref]
//!
//! # Usage
//!
//! For the purposes of brevity, any error checking has been removed. In real applications, always
//! check the return values of the [Msi] methods.
//!
//! First, get a reference to the [Msi] struct:
//! ```rust,ignore
//! let msi = &peripherals.clocks.msi;
//! ```
//!
//! ## Start the clock
//!
//! ```rust,ignore
//! msi.enable();
//! ```
//!
//! ## Stop the clock
//!
//! ```rust,ignore
//! msi.disable();
//! ```
//!
//! ## Check if the clock is enabled
//! ```rust,ignore
//! if msi.is_enabled() {
//!     /* Do something */
//! } else {
//!     /* Do something */
//! }
//! ```
//!
//! ## Get the frequency of the clock
//! ```rust,ignore
//! let msi_frequency_mhz = msi.get_frequency_mhz().unwrap();
//! ```
//!
//! [^doc_ref]: See section 7.2.3 of RM0453.

use crate::rcc::registers::Rcc;

use kernel::ErrorCode;
use kernel::debug;

/// MSI frequency in MHz after a reset
pub const MSI_DEFAULT_FREQUENCY_MHZ: usize = 4;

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
    ///   ensure the MSI clock is running.
    pub fn enable(&self) -> Result<(), ErrorCode> {
        self.rcc.set_msi_enable(true);

        for _ in 0..100 {
            if self.rcc.is_msi_is_ready() {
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
    ///   not running.
    pub fn disable(&self) -> Result<(), ErrorCode> {
        if self.rcc.is_msi_clock_system_clock() {
            return Err(ErrorCode::FAIL);
        }

        self.rcc.set_msi_enable(false);

        for _ in 0..100 {
            if !self.rcc.is_msi_is_ready() {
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
        self.rcc.is_msi_enabled()
    }

    /// Get the frequency in Hz of the MSI clock.
    ///
    /// Use [Clocks::set_msi_frequency](crate::clocks::Clocks::set_msi_frequency) to change it.
    ///
    /// # Returns
    ///
    /// + [Some]\(frequency_hz\): if the MSI clock is enabled.
    /// + [None]: if the MSI clock is disabled.
    pub fn get_frequency_hz(&self) -> Option<usize> {
        if self.is_enabled() {
            Some(self.rcc.get_msi_frequency().frequency_hz() as usize)
        } else {
            None
        }
    }

    /// Get the frequency in MHz (rounded down) of the MSI clock.
    ///
    /// # Returns
    ///
    /// + [Some]\(frequency_mhz\): if the MSI clock is enabled.
    /// + [None]: if the MSI clock is disabled.
    pub fn get_frequency_mhz(&self) -> Option<usize> {
        self.get_frequency_hz()
            .map(|frequency| frequency / 1_000_000)
    }
}

/// Tests for the MSI clock
///
/// This module ensures that the MSI clock works as expected. If changes are brought to the MSI
/// clock, ensure to run all the tests to see if anything is broken.
///
/// # Usage
///
/// First, import the [crate::clocks::msi] module in the desired board main file:
///
/// ```rust,ignore
/// use stm32wl5x::clocks::msi;
/// ```
///
/// Then, to run the tests, put the following line before [kernel::process::load_processes]:
///
/// ```rust,ignore
/// msi::tests::run(&peripherals.clocks.msi);
/// ```
///
/// If everything works as expected, the following message should be printed on the kernel console:
///
/// ```text
/// ===============================================
/// Testing MSI...
/// Finished testing MSI. Everything is alright!
/// ===============================================
/// ```
///
/// **NOTE:** All these tests assume default boot configuration.
pub mod tests {
    use super::{ErrorCode, MSI_DEFAULT_FREQUENCY_MHZ, Msi, debug};

    /// Run the entire test suite.
    pub fn run(msi: &Msi) {
        debug!("");
        debug!("===============================================");
        debug!("Testing MSI...");

        // By default, the MSI clock is enabled
        assert!(msi.is_enabled());

        // MSI frequency is 4MHz
        assert_eq!(Some(MSI_DEFAULT_FREQUENCY_MHZ), msi.get_frequency_mhz());

        // Nothing should happen if the MSI clock is being enabled when already running
        assert_eq!(Ok(()), msi.enable());

        // Impossible to disable the MSI clock since it is the system clock source
        assert_eq!(Err(ErrorCode::FAIL), msi.disable());

        debug!("Finished testing MSI. Everything is alright!");
        debug!("===============================================");
        debug!("");
    }
}
