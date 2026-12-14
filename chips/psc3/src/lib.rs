// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Infineon Technologies AG 2026.

//! PSC3 support crate

#![no_std]
// Increase the recursion limit for SRSS Registers
#![recursion_limit = "512"]

use cortexm33::{CortexM33, CortexMVariant, unhandled_interrupt};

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
    unhandled_interrupt,           // NMI
    CortexM33::HARD_FAULT_HANDLER, // Hard Fault
    unhandled_interrupt,           // MemManage
    unhandled_interrupt,           // BusFault
    unhandled_interrupt,           // UsageFault
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    CortexM33::SVC_HANDLER, // SVC
    unhandled_interrupt,    // DebugMon
    unhandled_interrupt,
    unhandled_interrupt,        // PendSV
    CortexM33::SYSTICK_HANDLER, // SysTick
];

#[cfg_attr(all(target_arch = "arm", target_os = "none"), link_section = ".irqs")]
// used Ensures that the symbol is kept until the final binary
#[cfg_attr(all(target_arch = "arm", target_os = "none"), used)]
pub static IRQS: [unsafe extern "C" fn(); 140] = [CortexM33::GENERIC_ISR; 140];

pub mod chip;
pub mod cpuss_ppu;
pub mod flashc;
pub mod gpio;
mod gpio_registers;
mod hsiom_registers;
pub mod icache;
pub mod interrupts;
pub mod peri;
pub mod peri_clk;
pub mod pwrmode;
pub mod ramc_ppu;
pub mod scb;
mod scb_registers;
pub mod srss;
mod srss_registers;
pub mod tcpwm;
