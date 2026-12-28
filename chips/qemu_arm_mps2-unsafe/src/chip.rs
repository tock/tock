// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Top-level chip definition for the ARM MPS2 ANXXX FPGA images.

use core::fmt::Write;

use cortexm::CortexMVariant;
use kernel::platform::chip::InterruptService;
use tock_registers_v0::Mmio32;

use crate::addresses;

pub type Mps2Mpu = cortexv7m::mpu::MPU<8, 32>;

pub struct QemuArmMps2Chip<'a, V: CortexMVariant, I: InterruptService + 'a> {
    mpu: Mps2Mpu,
    userspace_kernel_boundary: cortexm::syscall::SysCall<V>,
    interrupt_service: &'a I,
}

impl<'a, V: CortexMVariant, I: InterruptService + 'a> QemuArmMps2Chip<'a, V, I> {
    /// # Safety
    ///
    /// 1. Must only be called once, as it takes ownership of the MPU and
    ///    syscall-boundary hardware state.
    /// 2. May only called on a ARM MPS2 ANXXX chip.
    pub unsafe fn new(interrupt_service: &'a I) -> Self {
        let mpu = Mmio32::from_addr(addresses::MPU_BASE);
        Self {
            // Safety:
            // 1. The caller promised this is an ARM MPS2 ANXXX chip, and
            //    addresses::MPU_BASE is the address of a valid MPU on that
            //    chip.
            // 2. The caller promised this will only be called once and nothing
            //    else will touch the MPU.
            mpu: unsafe { Mps2Mpu::new(mpu) },
            userspace_kernel_boundary: cortexm::syscall::SysCall::new(),
            interrupt_service,
        }
    }
}

impl<'a, V: CortexMVariant, I: InterruptService + 'a> kernel::platform::chip::Chip
    for QemuArmMps2Chip<'a, V, I>
{
    type MPU = Mps2Mpu;
    type UserspaceKernelBoundary = cortexm::syscall::SysCall<V>;
    type ThreadIdProvider = cortexm::thread_id::CortexMThreadIdProvider;

    fn init() {
        // This board has no bootloader relocating the vector table, and no
        // documented errata to work around, so there is nothing to do beyond
        // unmasking interrupts at the NVIC.
        cortexm::nvic::enable_all();
    }

    fn mpu(&self) -> &Self::MPU {
        &self.mpu
    }

    fn userspace_kernel_boundary(&self) -> &Self::UserspaceKernelBoundary {
        &self.userspace_kernel_boundary
    }

    fn service_pending_interrupts(&self) {
        while let Some(interrupt) = cortexm::nvic::next_pending() {
            if !self.interrupt_service.service_interrupt(interrupt) {
                panic!("unhandled interrupt {}", interrupt);
            }
            let n = cortexm::nvic::Nvic::new(interrupt);
            n.clear_pending();
            n.enable();
        }
    }

    fn has_pending_interrupts(&self) -> bool {
        cortexm::nvic::has_pending()
    }

    fn sleep(&self) {
        cortexm::support::wfi(&kernel::create_capability!(
            kernel::capabilities::CpuStateControlCapability
        ));
    }

    fn with_interrupts_disabled<F, R>(&self, f: F) -> R
    where
        F: FnOnce() -> R,
    {
        cortexm::support::with_interrupts_disabled(f)
    }

    unsafe fn print_state(_this: Option<&Self>, write: &mut dyn Write) {
        V::print_cortexm_state(write);
    }
}
