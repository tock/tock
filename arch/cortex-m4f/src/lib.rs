// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Shared implementations for ARM Cortex-M4F MCUs.

#![no_std]
#![deny(clippy::missing_safety_doc)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::fmt::Write;

pub mod mpu {
    use kernel::utilities::StaticRef;

    pub type MPU = cortexv7m::mpu::MPU<8, 32>;

    /// SAFETY: The MPU registers are at this address per the ARM architecture
    /// documentation.
    const MPU_BASE_ADDRESS: StaticRef<cortexm::mpu::MpuRegisters> =
        unsafe { StaticRef::new(0xE000ED90 as *const cortexm::mpu::MpuRegisters) };

    /// Create a new MPU for the Cortex-M4F hardware.
    ///
    /// # Safety
    ///
    /// Callers must ensure the hardware is a valid Cortex-M4F chip and that the
    /// MPU hardware exists to enforce memory protection.
    pub unsafe fn new() -> MPU {
        // SAFETY: Satisfied by function-level requirements.
        unsafe { MPU::new(MPU_BASE_ADDRESS) }
    }
}

pub use cortexm::CortexMVariant;
pub use cortexm::dma_fence;
pub use cortexm::dwt;
pub use cortexm::initialize_ram_jump_to_main;
pub use cortexm::nvic;
pub use cortexm::scb;
pub use cortexm::semihosting;
pub use cortexm::support;
pub use cortexm::systick;
pub use cortexm::thread_id;
pub use cortexm::unhandled_interrupt;

// Enum with no variants to ensure that this type is not instantiable. It is
// only used to pass architecture-specific constants and functions via the
// `CortexMVariant` trait.
pub enum CortexM4F {}

impl cortexm::CortexMVariant for CortexM4F {
    const GENERIC_ISR: unsafe extern "C" fn() = cortexv7m::generic_isr_arm_v7m;
    const SYSTICK_HANDLER: unsafe extern "C" fn() = cortexv7m::systick_handler_arm_v7m;
    const SVC_HANDLER: unsafe extern "C" fn() = cortexv7m::svc_handler_arm_v7m;
    const HARD_FAULT_HANDLER: unsafe extern "C" fn() = cortexv7m::hard_fault_handler_arm_v7m;

    #[cfg(all(target_arch = "arm", target_os = "none"))]
    unsafe fn switch_to_user(
        user_stack: *const usize,
        process_regs: &mut [usize; 8],
    ) -> *const usize {
        // SAFETY: The MPU requirements are satisfied by function-level
        // requirements. We use a usize for cortexm::syscall::SVC_SWITCH_TO_APP.
        unsafe { cortexv7m::switch_to_user_arm_v7m(user_stack, process_regs) }
    }

    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    unsafe fn switch_to_user(
        _user_stack: *const usize,
        _process_regs: &mut [usize; 8],
    ) -> *const usize {
        unimplemented!()
    }

    #[inline]
    fn print_cortexm_state(writer: &mut dyn Write) {
        cortexm::print_cortexm_state(writer)
    }
}

pub mod syscall {
    pub type SysCall = cortexm::syscall::SysCall<crate::CortexM4F>;
}
