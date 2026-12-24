// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! VexRiscv-specific interrupt controller implementation

/// Rust wrapper around the raw CSR-based VexRiscv interrupt
/// controller
pub struct VexRiscvInterruptController {}

impl VexRiscvInterruptController {
    /// Construct a new VexRiscvInterruptController instance
    pub const fn new() -> Self {
        VexRiscvInterruptController {}
    }

    /// Return the next interrupt pending in hardware
    ///
    /// If no unmasked interrupt is pending, this function returns `None`.
    ///
    /// The ordering is determined by the interrupt number, lower
    /// having a higher priority.
    ///
    /// All interrupts are level-triggered. An interrupt remains pending
    /// until it is cleared in the peripheral that raised it.
    pub fn next_pending(&self) -> Option<usize> {
        // SAFETY: this only reads the VexRiscv-specific "IRQ pending" CSR,
        // which does not have any side effects. This CSR exists on all CPUs
        // supported by this crate.
        let pending = unsafe { vexriscv_irq_raw::irq_pending() };

        if pending == 0 {
            None
        } else {
            Some(pending.trailing_zeros() as usize)
        }
    }

    /// Suppress (mask) a specific interrupt source in the interrupt
    /// controller
    pub unsafe fn mask_interrupt(idx: usize) {
        vexriscv_irq_raw::irq_setmask(vexriscv_irq_raw::irq_getmask() & !(1 << idx));
    }

    /// Unsuppress (unmask) a specific interrupt source in the
    /// interrupt controller
    pub unsafe fn unmask_interrupt(idx: usize) {
        vexriscv_irq_raw::irq_setmask(vexriscv_irq_raw::irq_getmask() | (1 << idx));
    }

    /// Suppress (mask) all interrupts in the interrupt controller
    pub unsafe fn mask_all_interrupts() {
        vexriscv_irq_raw::irq_setmask(0);
    }

    /// Unsuppress (unmask) all interrupts in the interrupt controller
    pub unsafe fn unmask_all_interrupts() {
        vexriscv_irq_raw::irq_setmask(usize::MAX);
    }
}

mod vexriscv_irq_raw {
    //! These functions mirror those of litex/soc/cores/vexriscv/irq.h
    //! which might be unsafe for direct use or behave unexpectedly
    //! and are hence wrapped in this private module
    #![allow(dead_code)]

    /// defined in litex/soc/cores/cpu/vexriscv/csr-defs.h
    const CSR_IRQ_MASK: usize = 0xBC0;
    /// defined in litex/soc/cores/cpu/vexriscv/csr-defs.h
    const CSR_IRQ_PENDING: usize = 0xFC0;

    #[cfg(not(all(target_arch = "riscv32", target_os = "none")))]
    pub unsafe fn irq_getmask() -> usize {
        0
    }

    #[cfg(all(target_arch = "riscv32", target_os = "none"))]
    pub unsafe fn irq_getmask() -> usize {
        let mask: usize;
        use core::arch::asm;
        asm!("csrr {mask}, {csr}", mask = out(reg) mask, csr = const CSR_IRQ_MASK);
        mask
    }

    #[cfg(not(all(target_arch = "riscv32", target_os = "none")))]
    pub unsafe fn irq_setmask(_mask: usize) {}

    #[cfg(all(target_arch = "riscv32", target_os = "none"))]
    pub unsafe fn irq_setmask(mask: usize) {
        use core::arch::asm;
        asm!("csrw {csr}, {mask}", csr = const CSR_IRQ_MASK, mask = in(reg) mask);
    }

    #[cfg(not(all(target_arch = "riscv32", target_os = "none")))]
    pub unsafe fn irq_pending() -> usize {
        0
    }

    #[cfg(all(target_arch = "riscv32", target_os = "none"))]
    pub unsafe fn irq_pending() -> usize {
        let pending: usize;
        use core::arch::asm;
        asm!("csrr {pending}, {csr}", pending = out(reg) pending, csr = const CSR_IRQ_PENDING);
        pending
    }
}
