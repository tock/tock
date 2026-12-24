// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

use core::fmt::Write;
use kernel::debug;
use kernel::hil::time::Freq32KHz;
use kernel::platform::chip::InterruptService;
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

use crate::clint;
use crate::interrupts;
use rv32i::csr::{CSR, mcause, mstatus::mstatus};
use rv32i::pmp::{PMPUserMPU, simple::SimplePMP};

pub type ArtyExxClint<'a> = sifive::clint::Clint<'a, Freq32KHz>;

pub struct ArtyExx<'a, I: InterruptService + 'a> {
    pmp: PMPUserMPU<2, SimplePMP<4>>,
    userspace_kernel_boundary: rv32i::syscall::SysCall,
    clic: rv32i::clic::Clic,
    interrupt_service: &'a I,
}

pub struct ArtyExxDefaultPeripherals<'a> {
    pub machinetimer: ArtyExxClint<'a>,
    pub gpio_port: crate::gpio::Port<'a>,
    pub uart0: sifive::uart::Uart<'a>,
}

impl ArtyExxDefaultPeripherals<'_> {
    pub fn new() -> Self {
        Self {
            machinetimer: ArtyExxClint::new(&clint::CLINT_BASE),
            gpio_port: crate::gpio::Port::new(),
            uart0: sifive::uart::Uart::new(crate::uart::UART0_BASE, 32_000_000),
        }
    }

    // Resolves any circular dependencies and sets up deferred calls
    pub fn init(&'static self) {
        // By default the machine timer is enabled and will trigger interrupts. To
        // prevent that we can make the compare register very large to effectively
        // stop the interrupt from triggering, and then the machine timer can be
        // used later as needed.
        self.machinetimer.disable_machine_timer();

        kernel::deferred_call::DeferredCallClient::register(&self.uart0);
    }
}

impl InterruptService for ArtyExxDefaultPeripherals<'_> {
    fn service_interrupt(&self, interrupt: u32) -> bool {
        match interrupt {
            interrupts::MTIP => self.machinetimer.handle_interrupt(),

            interrupts::GPIO0 => self.gpio_port[0].handle_interrupt(),
            interrupts::GPIO1 => self.gpio_port[1].handle_interrupt(),
            interrupts::GPIO2 => self.gpio_port[2].handle_interrupt(),
            interrupts::GPIO3 => self.gpio_port[3].handle_interrupt(),
            interrupts::GPIO4 => self.gpio_port[4].handle_interrupt(),
            interrupts::GPIO5 => self.gpio_port[5].handle_interrupt(),
            interrupts::GPIO6 => self.gpio_port[6].handle_interrupt(),
            interrupts::GPIO7 => self.gpio_port[7].handle_interrupt(),
            interrupts::GPIO8 => self.gpio_port[8].handle_interrupt(),
            interrupts::GPIO9 => self.gpio_port[9].handle_interrupt(),
            interrupts::GPIO10 => self.gpio_port[10].handle_interrupt(),
            interrupts::GPIO11 => self.gpio_port[11].handle_interrupt(),
            interrupts::GPIO12 => self.gpio_port[12].handle_interrupt(),
            interrupts::GPIO13 => self.gpio_port[13].handle_interrupt(),
            interrupts::GPIO14 => self.gpio_port[14].handle_interrupt(),
            interrupts::GPIO15 => self.gpio_port[15].handle_interrupt(),

            interrupts::UART0 => self.uart0.handle_interrupt(),

            _ => return false,
        }
        true
    }
}

impl<'a, I: InterruptService + 'a> ArtyExx<'a, I> {
    pub unsafe fn new(interrupt_service: &'a I) -> Self {
        // Make a bit-vector of all interrupt locations that we actually intend
        // to use on this chip.
        // 0001 1111 1111 1111 1111 0000 0000 1000 0000
        let in_use_interrupts: u64 = 0x1FFFF0080;

        Self {
            pmp: PMPUserMPU::new(SimplePMP::new().unwrap()),
            userspace_kernel_boundary: rv32i::syscall::SysCall::new(),
            clic: rv32i::clic::Clic::new(in_use_interrupts),
            interrupt_service,
        }
    }

    pub fn enable_all_interrupts(&self) {
        self.clic.enable_all();
    }
}

impl<'a, I: InterruptService + 'a> kernel::platform::chip::Chip for ArtyExx<'a, I> {
    type MPU = PMPUserMPU<2, SimplePMP<4>>;
    type UserspaceKernelBoundary = rv32i::syscall::SysCall;
    type ThreadIdProvider = rv32i::thread_id::RiscvThreadIdProvider;

    fn init() {
        unsafe {
            configure_trap_handler();
        }
    }

    fn mpu(&self) -> &Self::MPU {
        &self.pmp
    }

    fn userspace_kernel_boundary(&self) -> &rv32i::syscall::SysCall {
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

        while let Some(interrupt) = self.clic.next_pending() {
            if !self.interrupt_service.service_interrupt(interrupt) {
                debug!("unhandled interrupt: {:?}", interrupt);
            }

            // Mark that we are done with this interrupt and the hardware
            // can clear it.
            self.clic.complete(interrupt);
        }

        // The trap handlers clear `MIE` when receiving an interrupt. Now that
        // we've handled all of them, enable CPU interrupts again.
        CSR.mstatus.modify(mstatus::mie::SET);
    }

    fn has_pending_interrupts(&self) -> bool {
        self.clic.has_pending()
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

    unsafe fn print_state(_this: Option<&Self>, write: &mut dyn Write) {
        rv32i::print_riscv_state(write);
    }
}

// Setup the function that should run when a trap happens.
//
// This needs to be chip specific because how the CLIC works is configured
// when the trap handler address is specified in mtvec, and that is only
// valid for platforms with a CLIC.
#[cfg(all(target_arch = "riscv32", target_os = "none"))]
pub unsafe fn configure_trap_handler() {
    use core::arch::asm;
    asm!(
        "
    // The csrw instruction writes a Control and Status Register (CSR)
    // with a new value.
    //
    // CSR 0x305 (mtvec, 'Machine trap-handler base address.') sets the
    // address of the trap handler. We do not care about its old value,
    // so we don't bother reading it. We want to enable direct CLIC mode
    // so we set the second lowest bit.
    lui  t0, %hi({start_trap})
    addi t0, t0, %lo({start_trap})
    ori  t0, t0, 0x02 // Set CLIC direct mode
    csrw 0x305, t0    // Write the mtvec CSR.
            ",
        start_trap = sym rv32i::start_trap,
        out("t0") _,
    );
}

// Mock implementation for tests on Travis-CI.
#[cfg(not(all(target_arch = "riscv32", target_os = "none")))]
pub unsafe fn configure_trap_handler() {
    unimplemented!()
}

/// Trap handler for board/chip specific code.
///
/// For the arty-e21 this gets called when an interrupt occurs while the chip is
/// in kernel mode.
#[export_name = "start_trap_rust_from_kernel"]
pub extern "C" fn start_trap_rust() {
    match mcause::Trap::from(CSR.mcause.extract()) {
        mcause::Trap::Interrupt(_interrupt) => {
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

        mcause::Trap::Exception(_exception) => {
            // Otherwise, the kernel encountered a fault...so panic!()?
            panic!("kernel exception");
        }
    }
}

/// Function that gets called if an interrupt occurs while an app was running.
///
/// mcause is passed in, and this function should ensure that the interrupt that
/// fired does not trigger again until the kernel handles it.
#[export_name = "_disable_interrupt_trap_rust_from_app"]
pub extern "C" fn disable_interrupt_trap_handler(_mcause: u32) {
    // As in [`start_trap_rust`], leave the interrupt pending and disable CPU
    // interrupts until [`Chip::service_pending_interrupts`] handles it.
    CSR.mstatus.modify(mstatus::mpie::CLEAR);
}

/// Array used to track the "trap handler active" state per hart.
///
/// The `riscv` crate requires chip crates to allocate an array to
/// track whether any given hart is currently in a trap handler. The
/// array must be zero-initialized.
#[export_name = "_trap_handler_active"]
static mut TRAP_HANDLER_ACTIVE: [usize; 1] = [0; 1];
