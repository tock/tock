// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Peripheral implementations for the STM32WL5xx MCU.
//!
//! STM32WL5xx: <https://www.st.com/en/microcontrollers-microprocessors/stm32wl5x-ex.html>

#![crate_name = "stm32wle5xx"]
#![crate_type = "rlib"]
#![no_std]

pub mod chip;
pub mod chip_specific;
pub mod nvic;

// Peripherals
pub mod device_signature;
pub mod exti;
pub mod gpio;
pub mod i2c;
pub mod pwr;
pub mod rcc;
pub mod spi;
pub mod subghz_radio;
pub mod syscfg;
pub mod tim2;
pub mod usart;

// Clocks
pub mod clocks;

use cortexm4::{CortexM4, CortexMVariant, unhandled_interrupt};

#[cfg_attr(
    all(target_arch = "arm", target_os = "none"),
    link_section = ".vectors"
)]
// used Ensures that the symbol is kept until the final binary
#[cfg_attr(all(target_arch = "arm", target_os = "none"), used)]
/// Cortex-M vector table entries from NMI onwards.
///
/// The first two entries (initial stack pointer and reset handler) come from
/// the board's `tock_entry!()`, which places them immediately before this
/// table.
pub static BASE_VECTORS: [unsafe extern "C" fn(); 14] = [
    unhandled_interrupt,          // NMI
    CortexM4::HARD_FAULT_HANDLER, // Hard Fault
    unhandled_interrupt,          // MemManage
    unhandled_interrupt,          // BusFault
    unhandled_interrupt,          // UsageFault
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    CortexM4::SVC_HANDLER, // SVC
    unhandled_interrupt,   // DebugMon
    unhandled_interrupt,
    unhandled_interrupt,       // PendSV
    CortexM4::SYSTICK_HANDLER, // SysTick
];
