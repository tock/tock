// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Shared implementations for ARM Cortex-M3 MCUs.

#![no_std]

use core::fmt::Write;

pub mod mpu {
    use tock_registers_v0::Mmio32;

    pub type MPU = cortexv7m::mpu::MPU<8, 32>;

    const MPU_BASE_ADDRESS: usize = 0xE000ED90;

    /// Create a new MPU for the Cortex-M3 hardware.
    ///
    /// # Safety
    ///
    /// 1. Callers must ensure the hardware is a valid Cortex-M3 chip and that
    ///    the MPU hardware exists to enforce memory protection.
    /// 2. No code other than the returned MPU may access the MPU's registers.
    pub unsafe fn new() -> MPU {
        let mmio = Mmio32::from_addr(MPU_BASE_ADDRESS);
        // Safety:
        // 1. The caller has guaranteed that this is a valid Cortex-M3, and
        //    MPU_BASE_ADDRESS is the address of a valid MPU on that chip.
        // 2. The caller guaranteed that no other code accesses the MPU's
        //    registers.
        unsafe { MPU::new(mmio) }
    }
}

pub use cortexm::CortexMVariant;
pub use cortexm::initialize_ram_jump_to_main;
pub use cortexm::interrupt_mask;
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
pub enum CortexM3 {}

impl cortexm::CortexMVariant for CortexM3 {
    const GENERIC_ISR: unsafe extern "C" fn() = cortexv7m::generic_isr_arm_v7m;
    const SYSTICK_HANDLER: unsafe extern "C" fn() = cortexv7m::systick_handler_arm_v7m;
    const SVC_HANDLER: unsafe extern "C" fn() = cortexv7m::svc_handler_arm_v7m;
    const HARD_FAULT_HANDLER: unsafe extern "C" fn() = cortexv7m::hard_fault_handler_arm_v7m;

    #[cfg(all(target_arch = "arm", target_os = "none"))]
    unsafe fn switch_to_user(
        user_stack: *const usize,
        process_regs: &mut [usize; 8],
    ) -> *const usize {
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
    unsafe fn print_cortexm_state(writer: &mut dyn Write) {
        cortexm::print_cortexm_state(writer)
    }
}

pub mod syscall {
    pub type SysCall = cortexm::syscall::SysCall<crate::CortexM3>;
}
