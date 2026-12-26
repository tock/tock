// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2024.

//! Generic support for all Cortex-M platforms.

#![no_std]

// The `cortexm` crate is only referenced through `sym` operands in our asm
// blocks, which are compiled only for ARM targets. On host (non-ARM) builds
// those blocks are cfg'd out, so the dependency appears unused and cargo
// reports `cargo::unused_dependencies`. To avoid that, we explicitly use the
// crate here.
use cortexm as _;

pub mod mpu {
    /// The v7m MPU implements the type extension feature for regions, so set
    /// `IMPL_TYPE_EXTENSION` to `true`.
    pub type MPU<const NUM_REGIONS: usize, const MIN_REGION_SIZE: usize> =
        cortexm::mpu::MPU<NUM_REGIONS, MIN_REGION_SIZE, true>;
}

/// ARMv7-M systick handler function.
///
/// For documentation of this function, please see
/// `CortexMVariant::SYSTICK_HANDLER`.
///
/// # Safety
///
/// - INPUTS:
///   - This reads the `lr`, which is part of the calling convention.
/// - OUTPUTS:
///   - This writes to `r0`, a caller-saved register.
/// - This does not fall-through, it branches at the end.
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[unsafe(naked)]
pub unsafe extern "C" fn systick_handler_arm_v7m() {
    use core::arch::naked_asm;
    naked_asm!(
        "
    // Use the CONTROL register to set the thread mode to privileged to switch
    // back to kernel mode.
    //
    // CONTROL[2]: FPCA (Floating-Point Context Active)
    //   0 = No active floating-point context
    //   1 = Floating-point context active (FPU registers saved on exception entry)
    // CONTROL[1]: SPSEL (Stack Pointer Select)
    //   0 = Main Stack Pointer (MSP) is used
    //   1 = Process Stack Pointer (PSP) is used
    // CONTROL[0]: nPriv (Priviledged Mode?)
    //   0 = Privileged in thread mode <--------- set to this here
    //   1 = User state in thread mode
    //
    // Do not change other CONTROL bits.
    mrs r0, CONTROL                   // r0 = CONTROL
    bic r0, r0, #1                    // r0 = r0 & ~0x1
    msr CONTROL, r0                   // CONTROL.nPriv = 0
    // CONTROL writes must be followed by an Instruction Synchronization Barrier
    // (ISB). https://developer.arm.com/documentation/dai0321/latest
    isb                               // synchronization barrier

    // The link register is set to the `EXC_RETURN` value on exception entry. To
    // ensure we continue executing in the kernel we ensure the SPSEL bit is set
    // to 0 to use the main (kernel) stack.
    bfc lr, #2, #1                    // LR = LR & !(0x1<<2)

    // This will resume in the switch_to_user function where application state
    // is saved and the scheduler can choose what to do next.
    bx lr
        "
    );
}

/// Handler of `svc` instructions on ARMv7-M.
///
/// For documentation of this function, please see
/// `CortexMVariant::SVC_HANDLER`.
///
/// # Safety
///
/// - INPUTS:
///   - This reads the `lr`, which is part of the calling convention.
/// - OUTPUTS:
///   - This writes to `r0`, a caller-saved register.
///   - This writes to `r1`, a caller-saved register.
/// - This does not fall-through, it branches at the end.
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[unsafe(naked)]
pub unsafe extern "C" fn svc_handler_arm_v7m() {
    use core::arch::naked_asm;
    naked_asm!(
        "
    // An application called a syscall. We mark this in the global variable
    // `SYSCALL_FIRED` which is stored in the syscall file.
    // `UserspaceKernelBoundary` will use this variable to decide why the app
    // stopped executing.
    ldr r0, ={syscall_fired}          // r0 = &SYSCALL_FIRED
    mov r1, #1                        // r1 = 1
    str r1, [r0]                      // *SYSCALL_FIRED = 1

    // Use the CONTROL register to set the thread mode to privileged to switch
    // back to kernel mode.
    //
    // CONTROL[2]: FPCA (Floating-Point Context Active)
    //   0 = No active floating-point context
    //   1 = Floating-point context active (FPU registers saved on exception entry)
    // CONTROL[1]: SPSEL (Stack Pointer Select)
    //   0 = Main Stack Pointer (MSP) is used
    //   1 = Process Stack Pointer (PSP) is used
    // CONTROL[0]: nPriv (Priviledged Mode?)
    //   0 = Privileged in thread mode <--------- set to this here
    //   1 = User state in thread mode
    //
    // Do not change other CONTROL bits.
    mrs r0, CONTROL                   // r0 = CONTROL
    bic r0, r0, #1                    // r0 = r0 & ~0x1
    msr CONTROL, r0                   // CONTROL.nPriv = 0
    // CONTROL writes must be followed by an Instruction Synchronization Barrier
    // (ISB). https://developer.arm.com/documentation/dai0321/latest
    isb

    // The link register is set to the `EXC_RETURN` value on exception entry. To
    // ensure we continue executing in the kernel we ensure the SPSEL bit is set
    // to 0 to use the main (kernel) stack.
    bfc lr, #2, #1                    // LR = LR & !(0x1<<2)

    // Return to the kernel.
    bx lr
        ",
        syscall_fired = sym cortexm::syscall::SYSCALL_FIRED,
    );
}

/// PendSV handler of ARMv7-M to switch from kernel to userspace.
///
/// For documentation of this function, please see
/// `CortexMVariant::PENDSV_HANDLER`.
///
/// # Safety
///
/// - INPUTS:
///   - This reads the `lr`, which is part of the calling convention.
/// - OUTPUTS:
///   - This writes to `r0`, a caller-saved register.
/// - This does not fall-through, it branches at the end.
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[unsafe(naked)]
pub unsafe extern "C" fn pendsv_handler_arm_v7m() {
    use core::arch::naked_asm;
    naked_asm!(
        "
    // Use the CONTROL register to set the thread mode to unprivileged to run
    // the application.
    //
    // CONTROL[2]: FPCA (Floating-Point Context Active)
    //   0 = No active floating-point context
    //   1 = Floating-point context active (FPU registers saved on exception entry)
    // CONTROL[1]: SPSEL (Stack Pointer Select)
    //   0 = Main Stack Pointer (MSP) is used
    //   1 = Process Stack Pointer (PSP) is used
    // CONTROL[0]: nPriv (Priviledged Mode?)
    //   0 = Privileged in thread mode
    //   1 = User state in thread mode <--------- set to this here
    //
    // Do not change other CONTROL bits.
    mrs r0, CONTROL                   // r0 = CONTROL
    orr r0, #1                        // r0 = r0 | 0x1
    msr CONTROL, r0                   // CONTROL.nPriv = 1
    // CONTROL writes must be followed by an Instruction Synchronization Barrier
    // (ISB). https://developer.arm.com/documentation/dai0321/latest
    isb

    // The link register is set to the `EXC_RETURN` value on exception entry. To
    // ensure we execute using the process stack we set the SPSEL bit to 1
    // to use the alternate (process) stack.
    orr lr, lr, #4                    // LR = LR | 0b100

    // Switch to the app.
    bx lr
        "
    );
}

/// Generic interrupt handler for ARMv7-M instruction sets.
///
/// For documentation of this function, see `CortexMVariant::GENERIC_ISR`.
///
/// # Safety
///
/// - INPUTS:
///   - This reads the `lr`, which is part of the calling convention.
/// - OUTPUTS:
///   - This writes to `r0`, a caller-saved register.
///   - This writes to `r2`, a caller-saved register.
///   - This writes to `r3`, a caller-saved register.
/// - This does not fall-through, it branches at the end.
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[unsafe(naked)]
pub unsafe extern "C" fn generic_isr_arm_v7m() {
    use core::arch::naked_asm;
    naked_asm!(
        "
    // Use the CONTROL register to set the thread mode to privileged to ensure
    // we are executing as the kernel. This may be redundant if the interrupt
    // happened while the kernel code was executing.
    //
    // CONTROL[2]: FPCA (Floating-Point Context Active)
    //   0 = No active floating-point context
    //   1 = Floating-point context active (FPU registers saved on exception entry)
    // CONTROL[1]: SPSEL (Stack Pointer Select)
    //   0 = Main Stack Pointer (MSP) is used
    //   1 = Process Stack Pointer (PSP) is used
    // CONTROL[0]: nPriv (Priviledged Mode?)
    //   0 = Privileged in thread mode <--------- set to this here
    //   1 = User state in thread mode
    //
    // Do not change other CONTROL bits.
    mrs r0, CONTROL                   // r0 = CONTROL
    bic r0, r0, #1                    // r0 = r0 & ~0x1
    msr CONTROL, r0                   // CONTROL.nPriv = 0
    // CONTROL writes must be followed by an Instruction Synchronization Barrier
    // (ISB). https://developer.arm.com/documentation/dai0321/latest
    isb

    // Now need to disable the interrupt that fired in the NVIC to ensure it
    // does not trigger again before the scheduler has a chance to handle it. We
    // do this here in assembly for performance.
    //
    // The general idea is:
    // 1. Get the index of the interrupt that occurred.
    // 2. Set the disable bit for that interrupt in the NVIC.

    // Find the ISR number (`index`) by looking at the low byte of the IPSR
    // registers.
    mrs r0, IPSR                      // r0 = Interrupt Program Status Register (IPSR)
    and r0, #0xff                     // r0 = r0 & 0xFF; Get lowest 8 bits
    sub r0, #16                       // r0 = r0 - 16;   ISRs start at 16, so subtract 16 to get zero-indexed.

    // Now disable that interrupt in the NVIC.
    // High level:
    //    r0 = index
    //    NVIC.ICER[r0 / 32] = 1 << (r0 & 31)
    lsrs r2, r0, #5                   // r2 = r0 / 32
    // r0 = 1 << (r0 & 31)
    movs r3, #1                       // r3 = 1
    and r0, r0, #31                   // r0 = r0 & 31
    lsl r0, r3, r0                    // r0 = r3 << r0

    // Load the ICER register address.
    ldr r3, =0xe000e180               // r3 = &NVIC.ICER

    // Here:
    // - `r2` is index / 32
    // - `r3` is &NVIC.ICER
    // - `r0` is 1 << (index & 31)
    str r0, [r3, r2, lsl #2]          // *(r3 + r2 * 4) = r0

    // The pending bit in ISPR might be reset by hardware for pulse interrupts
    // at this point. So set it here again so the interrupt does not get lost in
    // `service_pending_interrupts()`.
    ldr r3, =0xe000e200               // r3 = &NVIC.ISPR
    str r0, [r3, r2, lsl #2]          // *(r3 + r2 * 4) = r0

    // The link register is set to the `EXC_RETURN` value on exception entry. To
    // ensure we continue executing in the kernel we ensure the SPSEL bit is set
    // to 0 to use the main (kernel) stack.
    bfc lr, #2, #1                    // LR = LR & !(0x1<<2)

    // Now we can return from the interrupt context and resume what we were
    // doing. If an app was executing we will switch to the kernel so it can
    // choose whether to service the interrupt.
    bx lr
        "
    );
}

/// Assembly function to switch into userspace and store/restore application
/// state.
///
/// For documentation of this function, please see
/// `CortexMVariant::switch_to_user`.
#[cfg(all(target_arch = "arm", target_os = "none"))]
pub unsafe fn switch_to_user_arm_v7m(
    mut user_stack: *const usize,
    process_regs: &mut [usize; 8],
) -> *const usize {
    use core::arch::asm;
    // # Safety
    //
    // - INPUTS:
    //   - This uses `r0`, which is specified as an input from `user_stack`.
    //   - This uses `r1`, which is specified as an input from `process_regs`.
    // - CALLER-SAVED registers:
    //   - This uses `r6`, which is replaced before exiting asm.
    //   - This uses `r7`, which is replaced before exiting asm.
    //   - This uses `r9`, which is replaced before exiting asm.
    // - OUTPUTS:
    //   - This writes `r0` which is specified as an output.
    //   - This writes `r2` which is specified as an output.
    //   - This writes `r3` which is specified as an output.
    //   - This writes `r4` which is specified as an output.
    //   - This writes `r5` which is specified as an output.
    //   - This writes `r8` which is specified as an output.
    //   - This writes `r10` which is specified as an output.
    //   - This writes `r11` which is specified as an output.
    //   - This writes `r12` which is specified as an output.
    // - Options set:
    // - Options not set:
    //   - nomem: We read and write memory.
    //   - nostack: We use the stack.
    //   - preserves_flags: This likely change flags in userspace.
    //   - pure: not required
    //   - readonly: implied by nomem
    //   - noreturn: we do fall-through
    //   - att_syntax: not on arm
    //   - raw: not required
    unsafe {
        asm!(
            "
    // Rust `asm!()` macro (as of May 2021) will not let us mark r6, r7 and r9
    // as clobbers. r6 and r9 is used internally by LLVM, and r7 is used for
    // the frame pointer. However, in the process of restoring and saving the
    // process's registers, we do in fact clobber r6, r7 and r9. So, we work
    // around this by doing our own manual saving of r6 using r2, r7 using r3,
    // r9 using r12, and then mark those as clobbered.
    mov r2, r6                        // r2 = r6
    mov r3, r7                        // r3 = r7
    mov r12, r9                       // r12 = r9

    // The arguments passed in are:
    // - `r0` is the bottom of the user stack
    // - `r1` is a reference to `CortexMStoredState.regs`

    // Load bottom of stack into Process Stack Pointer.
    msr psp, r0                       // PSP = r0

    // Set the PendSV exception to pending to request a switch to the application.
    // The kernel runs with interrupts masked, so it is only taken once we unmask
    // them below. See the documentation of the `cortexm` crate.
    ldr r4, =0xe000ed04               // r4 = &SCB.ICSR
    mov r5, #0x10000000               // r5 = ICSR.PENDSVSET
    str r5, [r4]                      // *ICSR = PENDSVSET

    // Load non-hardware-stacked registers from the process stored state. Ensure
    // that the address register (right now r1) is stored in a callee saved
    // register.
    ldmia r1, {{r4-r11}}              // r4 = r1[0], r5 = r1[1], ...

    // Ensure that PendSV is pending before we unmask interrupts. Otherwise, the
    // CPU could take another pending interrupt first.
    //
    // Writes to ICSR must be followed by a DSB, which completes the write, and
    // an ISB, which makes its side effects visible (ARM DDI 0403E.b §A3.7).
    // ARMv8-M also uses this code, where a DSB alone is not sufficient
    // (ARM DDI 0553B.o §B7.13.7).
    dsb
    isb

    // Unmask interrupts, which switches to the application.
    //
    // As documented on the `cortexm` crate, Tock's PendSV runs with the
    // highest priority. Unmasking interrupts allows the CPU to also run any
    // other pending interrupt handlers (e.g., SysTick), _after_ PendSV has
    // switched to the process. These handlers will then immediately switch
    // back to the kernel.
    //
    // `cpsie` must be followed by an ISB for the new execution priority to be
    // visible (ARM DDI 0403E.b §B5.2.1), and for PendSV to be taken before any
    // following instructions (AN321, ARM DAI 0321A §4.7). Otherwise, a Cortex-M3
    // or M4 may execute up to two more instructions before it.
    // AN321 only applies to v6-M and v7-M, for ARMv8-M we rely on its
    // backward-compatibility to ARMv7-M.
    cpsie i
    isb

    // When execution returns here we have switched back to the kernel from the
    // application. Mask interrupts again while the kernel is running.
    //
    // No barrier required, `cpsid` is self-synchronizing
    // (ARM DDI 0403E.b §B5.2.1; AN321, ARM DAI 0321A §4.8).
    // AN321 only applies to v6-M and v7-M, for ARMv8-M we rely on its
    // backward-compatibility to ARMv7-M.
    cpsid i

    // Push non-hardware-stacked registers into the saved state for the
    // application.
    stmia r1, {{r4-r11}}              // r1[0] = r4, r1[1] = r5, ...

    // Update the user stack pointer with the current value after the
    // application has executed.
    mrs r0, PSP                       // r0 = PSP

    // Need to restore r6, r7 and r12 since we clobbered them when switching to
    // and from the app.
    mov r6, r2                        // r6 = r2
    mov r7, r3                        // r7 = r3
    mov r9, r12                       // r9 = r12
            ",
            inout("r0") user_stack,
            in("r1") process_regs,
            out("r2") _,
            out("r3") _,
            out("r4") _,
            out("r5") _,
            out("r8") _,
            out("r10") _,
            out("r11") _,
            out("r12") _,
        );

        user_stack
    }
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
/// Continue the hardfault handler for all hard-faults that occurred
/// during kernel execution. This function must never return.
unsafe extern "C" fn hard_fault_handler_arm_v7m_kernel(
    faulting_stack: *mut u32,
    stack_overflow: u32,
) -> ! {
    if stack_overflow != 0 {
        // Panic to show the correct error.
        panic!("kernel stack overflow");
    } else {
        // Show the normal kernel hardfault message.

        // Get the stacked copies of caller-saved registers and other state.
        //
        // # Safety
        //
        // Because we verified there was not a stack overflow when the hardware
        // pushed these values to the stack, these are valid pointers to
        // allocated memory.
        let (
            stacked_r0,
            stacked_r1,
            stacked_r2,
            stacked_r3,
            stacked_r12,
            stacked_lr,
            stacked_pc,
            stacked_xpsr,
        ) = unsafe {
            let r0: u32 = *faulting_stack.add(0);
            let r1: u32 = *faulting_stack.add(1);
            let r2: u32 = *faulting_stack.add(2);
            let r3: u32 = *faulting_stack.add(3);
            let r12: u32 = *faulting_stack.add(4);
            let lr: u32 = *faulting_stack.add(5);
            let pc: u32 = *faulting_stack.add(6);
            let xpsr: u32 = *faulting_stack.add(7);

            (r0, r1, r2, r3, r12, lr, pc, xpsr)
        };

        let mode_str = "Kernel";

        // Extract symbols from the linker script
        let (estack, sstack) = {
            // # Safety
            //
            // Linker script symbols are value-less entities, a concept that
            // does not map onto any actual Rust type (as of July 2026). The
            // only valid operation on these "types" is taking their address.
            // We scope the declaration to a dedicated block here to ensure no
            // invalid access attempts.
            unsafe extern "C" {
                static _estack: u8;
                static _sstack: u8;
            }
            let estack: u32 = core::ptr::addr_of!(_estack) as u32;
            let sstack: u32 = core::ptr::addr_of!(_sstack) as u32;
            (estack, sstack)
        };

        // Read system status registers.
        //
        // # Safety
        //
        // These are the valid locations of 32-bit registers.
        let (shcsr, cfsr, hfsr, mmfar, bfar) = unsafe {
            let shcsr: u32 = core::ptr::read_volatile(0xE000ED24 as *const u32);
            let cfsr: u32 = core::ptr::read_volatile(0xE000ED28 as *const u32);
            let hfsr: u32 = core::ptr::read_volatile(0xE000ED2C as *const u32);
            let mmfar: u32 = core::ptr::read_volatile(0xE000ED34 as *const u32);
            let bfar: u32 = core::ptr::read_volatile(0xE000ED38 as *const u32);
            (shcsr, cfsr, hfsr, mmfar, bfar)
        };

        let iaccviol = (cfsr & 0x01) == 0x01;
        let daccviol = (cfsr & 0x02) == 0x02;
        let munstkerr = (cfsr & 0x08) == 0x08;
        let mstkerr = (cfsr & 0x10) == 0x10;
        let mlsperr = (cfsr & 0x20) == 0x20;
        let mmfarvalid = (cfsr & 0x80) == 0x80;

        let ibuserr = ((cfsr >> 8) & 0x01) == 0x01;
        let preciserr = ((cfsr >> 8) & 0x02) == 0x02;
        let impreciserr = ((cfsr >> 8) & 0x04) == 0x04;
        let unstkerr = ((cfsr >> 8) & 0x08) == 0x08;
        let stkerr = ((cfsr >> 8) & 0x10) == 0x10;
        let lsperr = ((cfsr >> 8) & 0x20) == 0x20;
        let bfarvalid = ((cfsr >> 8) & 0x80) == 0x80;

        let undefinstr = ((cfsr >> 16) & 0x01) == 0x01;
        let invstate = ((cfsr >> 16) & 0x02) == 0x02;
        let invpc = ((cfsr >> 16) & 0x04) == 0x04;
        let nocp = ((cfsr >> 16) & 0x08) == 0x08;
        let unaligned = ((cfsr >> 16) & 0x100) == 0x100;
        let divbysero = ((cfsr >> 16) & 0x200) == 0x200;

        let vecttbl = (hfsr & 0x02) == 0x02;
        let forced = (hfsr & 0x40000000) == 0x40000000;

        let ici_it = (((stacked_xpsr >> 25) & 0x3) << 6) | ((stacked_xpsr >> 10) & 0x3f);
        let thumb_bit = ((stacked_xpsr >> 24) & 0x1) == 1;
        let exception_number = (stacked_xpsr & 0x1ff) as usize;

        panic!(
            "{} HardFault.\r\n\
         \tr0  0x{:x}\r\n\
         \tr1  0x{:x}\r\n\
         \tr2  0x{:x}\r\n\
         \tr3  0x{:x}\r\n\
         \tr12 0x{:x}\r\n\
         \tlr  0x{:x}\r\n\
         \tpc  0x{:x}\r\n\
         \tpsr 0x{:x} [ N {} Z {} C {} V {} Q {} GE {}{}{}{} ; ICI.IT {} T {} ; Exc {}-{} ]\r\n\
         \tsp  0x{:x}\r\n\
         \ttop of stack     0x{:x}\r\n\
         \tbottom of stack  0x{:x}\r\n\
         \tSHCSR 0x{:x}\r\n\
         \tCFSR  0x{:x}\r\n\
         \tHSFR  0x{:x}\r\n\
         \tInstruction Access Violation:       {}\r\n\
         \tData Access Violation:              {}\r\n\
         \tMemory Management Unstacking Fault: {}\r\n\
         \tMemory Management Stacking Fault:   {}\r\n\
         \tMemory Management Lazy FP Fault:    {}\r\n\
         \tInstruction Bus Error:              {}\r\n\
         \tPrecise Data Bus Error:             {}\r\n\
         \tImprecise Data Bus Error:           {}\r\n\
         \tBus Unstacking Fault:               {}\r\n\
         \tBus Stacking Fault:                 {}\r\n\
         \tBus Lazy FP Fault:                  {}\r\n\
         \tUndefined Instruction Usage Fault:  {}\r\n\
         \tInvalid State Usage Fault:          {}\r\n\
         \tInvalid PC Load Usage Fault:        {}\r\n\
         \tNo Coprocessor Usage Fault:         {}\r\n\
         \tUnaligned Access Usage Fault:       {}\r\n\
         \tDivide By Zero:                     {}\r\n\
         \tBus Fault on Vector Table Read:     {}\r\n\
         \tForced Hard Fault:                  {}\r\n\
         \tFaulting Memory Address: (valid: {}) {:#010X}\r\n\
         \tBus Fault Address:       (valid: {}) {:#010X}\r\n\
         ",
            mode_str,
            stacked_r0,
            stacked_r1,
            stacked_r2,
            stacked_r3,
            stacked_r12,
            stacked_lr,
            stacked_pc,
            stacked_xpsr,
            (stacked_xpsr >> 31) & 0x1,
            (stacked_xpsr >> 30) & 0x1,
            (stacked_xpsr >> 29) & 0x1,
            (stacked_xpsr >> 28) & 0x1,
            (stacked_xpsr >> 27) & 0x1,
            (stacked_xpsr >> 19) & 0x1,
            (stacked_xpsr >> 18) & 0x1,
            (stacked_xpsr >> 17) & 0x1,
            (stacked_xpsr >> 16) & 0x1,
            ici_it,
            thumb_bit,
            exception_number,
            ipsr_isr_number_to_str(exception_number),
            faulting_stack as u32,
            estack,
            sstack,
            shcsr,
            cfsr,
            hfsr,
            iaccviol,
            daccviol,
            munstkerr,
            mstkerr,
            mlsperr,
            ibuserr,
            preciserr,
            impreciserr,
            unstkerr,
            stkerr,
            lsperr,
            undefinstr,
            invstate,
            invpc,
            nocp,
            unaligned,
            divbysero,
            vecttbl,
            forced,
            mmfarvalid,
            mmfar,
            bfarvalid,
            bfar
        );
    }
}

/// ARMv7-M hardfault handler.
///
/// For documentation of this function, please see
/// `CortexMVariant::HARD_FAULT_HANDLER_HANDLER`.
///
/// # Safety
///
/// - INPUTS:
///   - This reads the `lr`, which is part of the calling convention.
/// - OUTPUTS:
///   - This writes to `r0`, a caller-saved register.
///   - This writes to `r1`, a caller-saved register.
///   - This writes to `r2`, a caller-saved register.
///   - This writes to `r3`, a caller-saved register.
/// - This does not fall-through, it branches at the end.
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[unsafe(naked)]
pub unsafe extern "C" fn hard_fault_handler_arm_v7m() {
    use core::arch::naked_asm;
    // First need to determine if this a kernel fault or a userspace fault, and store
    // the unmodified stack pointer. Place these values in registers, then call
    // a non-naked function, to allow for use of rust code alongside inline asm.
    // Because calling a function increases the stack pointer, we have to check for a kernel
    // stack overflow and adjust the stack pointer before we branch
    naked_asm!(
        "
    // Check the EXC_RETURN SPSEL field to determine if this fault happened
    // while the kernel was executing or while an app was executing.
    //
    // - r0 stores the stack pointer with the exception stack frame
    // - r1 stores whether there was a stack overflow
    // - r2 is 1 if the kernel was executing, 0 if an app was executing.
    mov    r2, 0                      // r2 = 0
    tst    lr, #4                     // lr & 0b100 == 0? (check SPSEL flag)
    itte   eq                         // if SPSEL==0, run next two instructions, else, run 3rd instruction.
    mrseq  r0, msp                    // r0 = kernel stack pointer, if SPSEL==0 (MSP was in use)
    addeq  r2, 1                      // r2 = 1, kernel was executing, if SPSEL==0 (MSP was in use)
    mrsne  r0, psp                    // r0 = userland stack pointer, if SPSEL==1 (PSP was in use)

    // Need to determine if we had a stack overflow before we push anything
    // on to the stack. We check this by looking at the BusFault Status
    // Register's (BFSR) `LSPERR` and `STKERR` bits to see if the hardware
    // had any trouble stacking important registers to the stack during the
    // fault. If so, then we cannot use this stack while handling this fault
    // or we will trigger another fault.
    ldr    r3, =0xE000ED29            // r3 = SCB BFSR register address
    ldrb   r3, [r3]                   // r3 = BFSR
    tst    r3, #0x30                  // r3 = BFSR & 0b00110000; LSPERR & STKERR bits
    ite    ne                         // check if the result of that bitwise AND was not 0
    movne  r1, #1                     // r1 = 1, if BFSR & 0b00110000 != 0
    moveq  r1, #0                     // r1 = 0, if BFSR & 0b00110000 == 0
    and    r3, r2, r1                 // r3 = r1 & r2, r3 is 1 if kernel executing and (LSPERR | STKERR)
    cmp    r3, #1                     // update condition codes to reflect if r1 == 1 && r2 == 1
    itt    eq                         // if r3==1 run the next 2 instructions, else skip to branch
    // If true, The hardware couldn't use the stack, so we have no saved data
    // and we cannot use the kernel stack as is. We just want to report that
    // the kernel's stack overflowed, since that is essential for
    // debugging.
    //
    // To make room for a panic!() handler stack, we just re-use the
    // kernel's original stack. This should in theory leave the bottom
    // of the stack where the problem occurred untouched should one want
    // to further debug.
    ldreq  r3, =_estack               // r3 = &_estack, if kernel executing and stack error
    moveq  sp, r3                     // sp = &_estack, if kernel executing and stack error

    // Finally, if the fault occurred in privileged mode (r2 == 1), branch
    // to non-naked handler.
    cmp    r2, #0                     // r2 == 0?
    // Per ARM calling convention, faulting stack is passed in r0, whether
    // there was a stack overflow in r1. This function must never return.
    bne    {kernel_hard_fault_handler} // if r2 != 0, branch to kernel hard fault handler

    // Otherwise, the hard fault occurred in userspace. In this case, read
    // the relevant SCB registers:
    ldr    r0, ={scb_registers}       // r0 = &SCB_REGISTERS, the address of the global variable
    ldr    r1, =0xE000ED14            // r1 = SCB CCR register address
    ldr    r2, [r1, #0]               // r2 = *CCR
    str    r2, [r0, #0]               // *&SCB_REGISTERS[0] = *CCR
    // Read MMFAR and BFAR first: the CFSR clear resets MMARVALID and BFARVALID.
    ldr    r2, [r1, #32]              // r2 = *MMFAR
    str    r2, [r0, #12]              // *&SCB_REGISTERS[3] = *MMFAR
    ldr    r2, [r1, #36]              // r2 = *BFAR
    str    r2, [r0, #16]              // *&SCB_REGISTERS[4] = *BFAR
    ldr    r2, [r1, #20]              // r2 = *CFSR
    str    r2, [r0, #4]               // *&SCB_REGISTERS[1] = *CFSR
    str    r2, [r1, #20]              // *CFSR = *CFSR, Clear saved bits of CFSR (write 1 to clear)
    ldr    r2, [r1, #24]              // r2 = *HFSR
    str    r2, [r0, #8]               // *&SCB_REGISTERS[2] = *HFSR
    str    r2, [r1, #24]              // *HFSR = *HFSR, Clear saved bits of HFSR (write 1 to clear)

    // Mark the global variable `APP_HARD_FAULT` with 1 so we know that the app
    // stopped executing because it faulted.
    ldr    r0, ={app_hard_fault}      // r0 = &APP_HARD_FAULT, the address of the global variable
    mov    r1, #1                     // r1 = 1
    str    r1, [r0, #0]               // *APP_HARD_FAULT = 1

    // Use the CONTROL register to set the thread mode to privileged to switch
    // back to kernel mode.
    //
    // CONTROL[2]: FPCA (Floating-Point Context Active)
    //   0 = No active floating-point context
    //   1 = Floating-point context active (FPU registers saved on exception entry)
    // CONTROL[1]: SPSEL (Stack Pointer Select)
    //   0 = Main Stack Pointer (MSP) is used
    //   1 = Process Stack Pointer (PSP) is used
    // CONTROL[0]: nPriv (Priviledged Mode?)
    //   0 = Privileged in thread mode <--------- set to this here
    //   1 = User state in thread mode
    //
    // Do not change other CONTROL bits.
    mrs    r0, CONTROL                // r0 = CONTROL
    bic    r0, r0, #1                 // r0 = r0 & ~0x1
    msr    CONTROL, r0                // CONTROL.nPriv = 0
    // CONTROL writes must be followed by an Instruction Synchronization Barrier
    // (ISB). https://developer.arm.com/documentation/dai0321/latest
    isb

    // The link register is set to the `EXC_RETURN` value on exception
    // entry. To ensure we continue executing in the kernel we ensure the
    // SPSEL bit is set to 0 to use the main (kernel) stack.
    bfc    lr, #2, #1                 // LR = LR & !(0x1<<2)

    // Return to the kernel.
    bx     lr
        ",
        kernel_hard_fault_handler = sym hard_fault_handler_arm_v7m_kernel,
        app_hard_fault = sym cortexm::syscall::APP_HARD_FAULT,
        scb_registers = sym cortexm::syscall::SCB_REGISTERS,
    );
}

// Table 2.5
// http://infocenter.arm.com/help/index.jsp?topic=/com.arm.doc.dui0553a/CHDBIBGJ.html
pub fn ipsr_isr_number_to_str(isr_number: usize) -> &'static str {
    match isr_number {
        0 => "Thread Mode",
        1 => "Reserved",
        2 => "NMI",
        3 => "HardFault",
        4 => "MemManage",
        5 => "BusFault",
        6 => "UsageFault",
        7..=10 => "Reserved",
        11 => "SVCall",
        12 => "Reserved for Debug",
        13 => "Reserved",
        14 => "PendSV",
        15 => "SysTick",
        16..=255 => "IRQn",
        _ => "(Unknown! Illegal value?)",
    }
}

///////////////////////////////////////////////////////////////////
// Mock implementations for running tests on CI.
//
// Since tests run on the local architecture, we have to remove any
// ARM assembly since it will not compile.
///////////////////////////////////////////////////////////////////

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub unsafe extern "C" fn systick_handler_arm_v7m() {
    unimplemented!()
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub unsafe extern "C" fn svc_handler_arm_v7m() {
    unimplemented!()
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub unsafe extern "C" fn pendsv_handler_arm_v7m() {
    unimplemented!()
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub unsafe extern "C" fn generic_isr_arm_v7m() {
    unimplemented!()
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub unsafe extern "C" fn switch_to_user_arm_v7m(
    _user_stack: *const u8,
    _process_regs: &mut [usize; 8],
) -> *const usize {
    unimplemented!()
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub unsafe extern "C" fn hard_fault_handler_arm_v7m() {
    unimplemented!()
}
