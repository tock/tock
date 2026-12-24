// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright OxidOS Automotive 2025 SRL.

#![no_std]
// `registers/rv_plic_regs` has many register definitions in `register_structs()!`
// and requires a deeper recursion limit than the default to fully expand.
#![recursion_limit = "512"]

use cortexm0p::{CortexM0P, CortexMVariant, unhandled_interrupt};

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
    CortexM0P::HARD_FAULT_HANDLER, // Hard Fault
    unhandled_interrupt,           // MemManage
    unhandled_interrupt,           // BusFault
    unhandled_interrupt,           // UsageFault
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    CortexM0P::SVC_HANDLER, // SVC
    unhandled_interrupt,    // DebugMon
    unhandled_interrupt,
    unhandled_interrupt,        // PendSV
    CortexM0P::SYSTICK_HANDLER, // SysTick
];

#[cfg_attr(
    all(target_arch = "arm", target_os = "none"),
    link_section = ".vectors"
)]
// used Ensures that the symbol is kept until the final binary
#[cfg_attr(all(target_arch = "arm", target_os = "none"), used)]
pub static IRQS: [unsafe extern "C" fn(); 8] = [CortexM0P::GENERIC_ISR; 8];

pub mod chip;
pub mod cpuss;
pub mod gpio;
pub mod hsiom;
pub mod peri;
pub mod scb;
pub mod srss;
pub mod tcpwm;
