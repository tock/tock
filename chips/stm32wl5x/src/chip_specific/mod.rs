// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! This module contains all chip-specific code.
//!
//! This module provides all the
//! chip-specific types and traits to be used by others modules in this crate or by other crates.

pub mod chip_specs;
pub mod clock_constants;
pub mod flash;

pub use chip_specs::{ChipSpecs, Stm32wl5xSpecs};
