// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Clock tree of the STM32WL5x (RM0453, section 7).
//!
//! MSI at 4 MHz is the system clock after a reset. To run at 48 MHz from HSI16:
//!
//! ```rust,ignore
//! clocks.hsi.enable()?;
//! clocks.pll.configure(PllSource::HSI16, PllTargets { r_mhz: Some(48), ..Default::default() }, 0)?;
//! clocks.set_sys_clock_source(SysClockSource::PLLRCLK)?;
//! ```

pub mod clocks;
pub mod hse;
pub mod hsi;
pub mod msi;
pub mod phclk;
pub mod pll;

pub use clocks::{Clocks, Stm32wl5xClocks};
