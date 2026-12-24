// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Shared implementations for ARM Cortex-M0+ MCUs.

#![no_std]

use core::fmt::Write;

pub mod mpu {
    use tock_registers_v0::Mmio32;

    /// The v6m MPU hardcodes the type extension field for regions to 0, so set
    /// `IMPL_TYPE_EXTENSION` to `false`.
    pub type MPU = cortexm::mpu::MPU<8, 256, false>;

    const MPU_BASE_ADDRESS: usize = 0xE000ED90;

    /// Create a new MPU for the Cortex-M0+ hardware.
    ///
    /// # Safety
    ///
    /// 1. Callers must ensure the hardware is a valid Cortex-M0+ chip and that
    ///    the MPU hardware exists to enforce memory protection.
    /// 2. No code other than the returned MPU may access the MPU's registers.
    pub unsafe fn new() -> MPU {
        let mmio = Mmio32::from_addr(MPU_BASE_ADDRESS);
        // Safety:
        // 1. The caller has guaranteed that this is a valid Cortex-M0+, and
        //    MPU_BASE_ADDRESS is the address of a valid MPU on that chip.
        // 2. The caller guaranteed that no other code accesses the MPU's
        //    registers.
        unsafe { MPU::new(mmio) }
    }
}

// Re-export the base generic cortex-m functions here as they are
// valid on cortex-m0.
pub use cortexm::support;

pub use cortexm::CortexMVariant;
pub use cortexm::initialize_ram_jump_to_main;
pub use cortexm::interrupt_mask;
pub use cortexm::nvic;
pub use cortexm::scb;
pub use cortexm::semihosting;
pub use cortexm::systick;
pub use cortexm::thread_id;
pub use cortexm::unhandled_interrupt;
use cortexm0::CortexM0;

// Mock implementation for tests on Travis-CI.
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub unsafe extern "C" fn svc_handler() {
    unimplemented!()
}

/// # Safety
///
/// - INPUTS:
///   - This reads the `lr`, which is part of the calling convention.
/// - OUTPUTS:
///   - This writes to `r0`, a caller-saved register.
///   - This writes to `r1`, a caller-saved register.
/// - This does not fall-through, it branches in both branches.
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[unsafe(naked)]
pub unsafe extern "C" fn svc_handler() {
    use core::arch::naked_asm;
    naked_asm!(
        "
    // First check to see which direction we are going in.
    //
    // We use `SVC_SWITCH_TO_APP`, which is set by the `switch_to_user` code,
    // to reliably determine if we should switch from kernel to user, or if this
    // is an `svc` issued from a userspace app. Upon switching to an app, we're
    // responsible for clearing `SVC_SWITCH_TO_APP`.
    //
    // This used to use the link register (containing EXC_RETURN)'s SPSEL bit,
    // but that turns out to be unreliable with tail-chained exception handlers.
    // See the doc comment on `SVC_SWITCH_TO_APP` for more information.
    ldr r0, ={svc_switch_to_app}      // r0 = &SVC_SWITCH_TO_APP
    ldr r1, [r0]                      // r1 = SVC_SWITCH_TO_APP
    cmp r1, #0                        // r1 == 0 (coming from app)
    beq 300f // to_kernel

    // If we get here, then this is a context switch from the kernel to the
    // application. We must clear `SVC_SWITCH_TO_APP`, such that we reliably
    // recognize the next `svc` as coming from an app.
    movs r1, #0                       // r1 = 0 (coming from app)
    str r1, [r0]                      // *&SVC_SWITCH_TO_APP = 0

    // Set thread mode to unprivileged to run the application.
    //
    // On v6m:
    //  - CONTROL[0] is nPriv, which we want to set to 1 here
    //  - CONTROL[1] is SPSEL, but **ignores writes in handler mode**
    //  - CONTROL[2:31] are RAZ/WI ; UNK/SBZP (ARM DDI 0419E §B1.4.5)
    // so it is safe to simply write the register without reading it first.
    movs r0, #1
    msr CONTROL, r0
    ldr r1, 200f // EXC_RETURN_PSP
    bx r1

300: // to_kernel
    ldr r0, ={syscall_fired}
    movs r1, #1
    str r1, [r0, #0]
    // Set thread mode to privileged as we switch back to the kernel.
    //
    // On v6m:
    //  - CONTROL[0] is nPriv, which we want to set to 0 here
    //  - CONTROL[1] is SPSEL, but **ignores writes in handler mode**
    //  - CONTROL[2:31] are RAZ/WI ; UNK/SBZP (ARM DDI 0419E §B1.4.5)
    // so it is safe to simply write the register without reading it first.
    movs r0, #0
    msr CONTROL, r0
    ldr r1, 100f // EXC_RETURN_MSP
    bx r1

    .align 4
100: // EXC_RETURN_MSP
    .word 0xFFFFFFF9
200: // EXC_RETURN_PSP
    .word 0xFFFFFFFD
        ",
        syscall_fired = sym cortexm::syscall::SYSCALL_FIRED,
        svc_switch_to_app = sym cortexm::syscall::SVC_SWITCH_TO_APP,
    );
}

// Enum with no variants to ensure that this type is not instantiable. It is
// only used to pass architecture-specific constants and functions via the
// `CortexMVariant` trait.
pub enum CortexM0P {}

impl cortexm::CortexMVariant for CortexM0P {
    const GENERIC_ISR: unsafe extern "C" fn() = CortexM0::GENERIC_ISR;
    const SYSTICK_HANDLER: unsafe extern "C" fn() = CortexM0::SYSTICK_HANDLER;
    const SVC_HANDLER: unsafe extern "C" fn() = svc_handler;
    const HARD_FAULT_HANDLER: unsafe extern "C" fn() = CortexM0::HARD_FAULT_HANDLER;

    #[cfg(all(target_arch = "arm", target_os = "none"))]
    unsafe fn switch_to_user(
        user_stack: *const usize,
        process_regs: &mut [usize; 8],
    ) -> *const usize {
        unsafe { CortexM0::switch_to_user(user_stack, process_regs) }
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
    pub type SysCall = cortexm::syscall::SysCall<crate::CortexM0P>;
}
