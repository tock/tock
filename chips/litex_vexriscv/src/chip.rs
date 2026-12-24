// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! High-level setup and interrupt mapping for the chip.

use core::fmt::Write;
use kernel::debug;
use kernel::platform::chip::InterruptService;
use rv32i::csr::{CSR, mcause, mie::mie, mstatus::mstatus};
use rv32i::pmp::{PMPUserMPU, kernel_protection::KernelProtectionPMP};
use rv32i::syscall::SysCall;
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

use crate::interrupt_controller::VexRiscvInterruptController;

// The VexRiscv "Secure" variant of
// [pythondata-cpu-vexriscv](https://github.com/litex-hub/pythondata-cpu-vexriscv)
// has 16 PMP slots
pub struct LiteXVexRiscv<I: 'static + InterruptService> {
    soc_identifier: &'static str,
    userspace_kernel_boundary: SysCall,
    interrupt_controller: VexRiscvInterruptController,
    pmp_mpu: PMPUserMPU<4, KernelProtectionPMP<16>>,
    interrupt_service: &'static I,
}

impl<I: 'static + InterruptService> LiteXVexRiscv<I> {
    pub unsafe fn new(
        soc_identifier: &'static str,
        interrupt_service: &'static I,
        pmp: KernelProtectionPMP<16>,
    ) -> Self {
        Self {
            soc_identifier,
            userspace_kernel_boundary: SysCall::new(),
            interrupt_controller: VexRiscvInterruptController::new(),
            pmp_mpu: PMPUserMPU::new(pmp),
            interrupt_service,
        }
    }

    pub unsafe fn unmask_interrupts(&self) {
        VexRiscvInterruptController::unmask_all_interrupts();
    }
}

impl<I: 'static + InterruptService> kernel::platform::chip::Chip for LiteXVexRiscv<I> {
    type MPU = PMPUserMPU<4, KernelProtectionPMP<16>>;
    type UserspaceKernelBoundary = SysCall;
    type ThreadIdProvider = rv32i::thread_id::RiscvThreadIdProvider;

    fn init() {}

    fn mpu(&self) -> &Self::MPU {
        &self.pmp_mpu
    }

    fn userspace_kernel_boundary(&self) -> &SysCall {
        &self.userspace_kernel_boundary
    }

    /// Service all pending interrupts.
    ///
    /// This disables CPU interrupt delivery (clearing `mstatus::MIE`) while
    /// handling interrupts. Before this function returns, it unconditionally
    /// enables interrupts by setting `mstatus::MIE`, regardless of the status of
    /// this bit prior to function entry.
    fn service_pending_interrupts(&self) {
        // The trap handlers clear `MIE` when receiving an interrupt. However, we
        // can also enter this function without having taken a trap, so make sure
        // that interrupts are disabled while we handle them.
        CSR.mstatus.modify(mstatus::mie::CLEAR);

        while let Some(interrupt) = self.interrupt_controller.next_pending() {
            if !self.interrupt_service.service_interrupt(interrupt as u32) {
                debug!("Unknown interrupt: {}", interrupt);
            }
        }

        // The trap handlers clear `MIE` when receiving an interrupt. Now that
        // we've handled all of them, enable CPU interrupts again.
        CSR.mstatus.modify(mstatus::mie::SET);
    }

    fn has_pending_interrupts(&self) -> bool {
        self.interrupt_controller.next_pending().is_some()
    }

    fn sleep(&self) {
        unsafe {
            rv32i::support::wfi();
        }
    }

    fn with_interrupts_disabled<F, R>(&self, f: F) -> R
    where
        F: FnOnce() -> R,
    {
        rv32i::support::with_interrupts_disabled(f)
    }

    unsafe fn print_state(this: Option<&Self>, writer: &mut dyn Write) {
        let _ = writer.write_fmt(format_args!(
            "\r\n---| LiteX configuration for {} |---",
            this.map_or("unknown board (in trap handler thread)", |t| t
                .soc_identifier),
        ));
        rv32i::print_riscv_state(writer);
        if let Some(t) = this {
            let _ = writer.write_fmt(format_args!("{}", t.pmp_mpu.pmp));
        }
    }
}

fn handle_exception(exception: mcause::Exception) {
    match exception {
        mcause::Exception::UserEnvCall | mcause::Exception::SupervisorEnvCall => (),

        mcause::Exception::InstructionMisaligned
        | mcause::Exception::InstructionFault
        | mcause::Exception::IllegalInstruction
        | mcause::Exception::Breakpoint
        | mcause::Exception::LoadMisaligned
        | mcause::Exception::LoadFault
        | mcause::Exception::StoreMisaligned
        | mcause::Exception::StoreFault
        | mcause::Exception::MachineEnvCall
        | mcause::Exception::InstructionPageFault
        | mcause::Exception::LoadPageFault
        | mcause::Exception::StorePageFault
        | mcause::Exception::Unknown => {
            panic!("fatal exception");
        }
    }
}

fn handle_interrupt(intr: mcause::Interrupt) {
    match intr {
        mcause::Interrupt::UserSoft
        | mcause::Interrupt::UserTimer
        | mcause::Interrupt::UserExternal => {
            debug!("unexpected user-mode interrupt");
        }
        mcause::Interrupt::SupervisorExternal
        | mcause::Interrupt::SupervisorTimer
        | mcause::Interrupt::SupervisorSoft => {
            debug!("unexpected supervisor-mode interrupt");
        }

        mcause::Interrupt::MachineSoft => {
            CSR.mie.modify(mie::msoft::CLEAR);
        }
        mcause::Interrupt::MachineTimer => {
            CSR.mie.modify(mie::mtimer::CLEAR);
        }
        mcause::Interrupt::MachineExternal => {
            // We don't handle interrupts synchronously here, and instead just
            // clear the `MPIE` flag, which upon trap return will clear the
            // `MIE` flag. The kernel loop will eventually call
            // [`Chip::service_pending_interrupts`], which services all pending
            // interrupts and re-enables `MIE`.
            //
            // We must not mask the interrupt here instead: when an
            // interrupt arrives after the kernel loop's last check for pending
            // interrupts, but before switching to a process, that process would
            // then run without being interrupted. By leaving the interrupt
            // pending in hardware, it causes an immediate return to the kernel
            // once `switch_to_process` re-enables `MIE`.
            CSR.mstatus.modify(mstatus::mpie::CLEAR);
        }

        mcause::Interrupt::Unknown(_) => {
            debug!("interrupt of unknown cause");
        }
    }
}

/// Trap handler for board/chip specific code.
///
/// This gets called when an interrupt occurs while the chip is in
/// kernel mode.
#[export_name = "start_trap_rust_from_kernel"]
pub unsafe extern "C" fn start_trap_rust() {
    match mcause::Trap::from(CSR.mcause.extract()) {
        mcause::Trap::Interrupt(interrupt) => {
            handle_interrupt(interrupt);
        }
        mcause::Trap::Exception(exception) => {
            handle_exception(exception);
        }
    }
}

/// Function that gets called if an interrupt occurs while an app was running.
///
/// mcause is passed in, and this function should ensure that the interrupt that
/// fired does not trigger again until the kernel handles it.
#[export_name = "_disable_interrupt_trap_rust_from_app"]
pub unsafe extern "C" fn disable_interrupt_trap_handler(mcause_val: u32) {
    match mcause::Trap::from(mcause_val as usize) {
        mcause::Trap::Interrupt(interrupt) => {
            handle_interrupt(interrupt);
        }
        _ => {
            panic!("unexpected non-interrupt\n");
        }
    }
}

/// Array used to track the "trap handler active" state per hart.
///
/// The `riscv` crate requires chip crates to allocate an array to
/// track whether any given hart is currently in a trap handler. The
/// array must be zero-initialized.
#[export_name = "_trap_handler_active"]
static mut TRAP_HANDLER_ACTIVE: [usize; 1] = [0; 1];
