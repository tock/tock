// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Reset and clock control (RM0453, section 7).

// The register accessors form a complete set, but some of them are not used by
// the current drivers.
#![allow(dead_code)]

pub mod analog;
pub mod gpio;
pub mod mco;
pub mod oscillator;
pub mod pll;
pub mod prescaler;
pub mod radio;
pub mod registers;
pub mod serial_com;
pub mod system;
pub mod system_clock;
pub mod timers;

pub use registers::Rcc;
