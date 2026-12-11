// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Helper functions for the Cortex-M architecture.

use crate::scb;
use kernel::capabilities;

/// NOP instruction
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[inline(always)]
pub fn nop() {
    use core::arch::asm;

    // # Safety
    //
    // - INPUTS: This does not use the existing value of any registers.
    // - OUTPUTS: This does not write any registers.
    // - Options set:
    //   - nomem: We do not read or write memory.
    //   - nostack: This does not use the stack.
    //   - preserves_flags: This does not change flags.
    // - Options not set:
    //   - pure: not required
    //   - readonly: implied by nomem
    //   - noreturn: we do fall-through
    //   - att_syntax: not on arm
    //   - raw: not required
    unsafe {
        asm!("nop", options(nomem, nostack, preserves_flags));
    }
}

/// WFI instruction
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[inline(always)]
pub fn wfi(_cap: &dyn capabilities::CpuStateControlCapability) {
    use core::arch::asm;

    // # Safety
    //
    // - INPUTS: This does not use the existing value of any registers.
    // - OUTPUTS: This does not write any registers.
    // - Options set:
    //   - nomem: We do not read or write memory.
    //   - nostack: This does not use the stack.
    //   - preserves_flags: This does not change flags.
    // - Options not set:
    //   - pure: not required
    //   - readonly: implied by nomem
    //   - noreturn: we do fall-through
    //   - att_syntax: not on arm
    //   - raw: not required
    unsafe {
        asm!("wfi", options(nomem, nostack, preserves_flags));
    }
}

/// Single-core critical section operation
#[cfg(all(target_arch = "arm", target_os = "none"))]
pub fn with_interrupts_disabled<F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    use core::arch::asm;
    // Set PRIMASK to disable interrupts.
    //
    // # Safety
    //
    // - INPUTS: This does not use the existing value of any registers.
    // - OUTPUTS: This does not write any registers.
    // - Options set:
    //   - nomem: We do not read or write memory.
    //   - nostack: This does not use the stack.
    //   - preserves_flags: This does not change flags.
    // - Options not set:
    //   - pure: not required
    //   - readonly: implied by nomem
    //   - noreturn: we do fall-through
    //   - att_syntax: not on arm
    //   - raw: not required
    unsafe {
        asm!("cpsid i", options(nomem, nostack, preserves_flags));
    }

    let res = f();

    // Unset PRIMASK to re-enable interrupts.
    //
    // # Safety
    //
    // - INPUTS: This does not use the existing value of any registers.
    // - OUTPUTS: This does not write any registers.
    // - Options set:
    //   - nomem: We do not read or write memory.
    //   - nostack: This does not use the stack.
    //   - preserves_flags: This does not change flags.
    // - Options not set:
    //   - pure: not required
    //   - readonly: implied by nomem
    //   - noreturn: we do fall-through
    //   - att_syntax: not on arm
    //   - raw: not required
    unsafe {
        asm!("cpsie i", options(nomem, nostack, preserves_flags));
    }
    res
}

/// NOP instruction (mock)
// Mock implementations for tests on Travis-CI.
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub fn nop() {
    unimplemented!()
}

/// WFI instruction (mock)
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub fn wfi(_cap: &dyn capabilities::CpuStateControlCapability) {
    unimplemented!()
}

/// Single-core critical section operation (mock)
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub fn with_interrupts_disabled<F, R>(_f: F) -> R
where
    F: FnOnce() -> R,
{
    unimplemented!()
}

/// Reset the chip.
pub fn reset(cap: &dyn capabilities::CpuStateControlCapability) -> ! {
    scb::reset(cap);
    loop {
        // This is required to avoid the empty loop clippy
        // warning #[warn(clippy::empty_loop)]
        nop();
    }
}

/// Check if we are executing in an interrupt handler or not.
///
/// Returns `true` if the CPU is executing in an interrupt handler. Returns
/// `false` if the chip is executing in thread mode.
#[cfg(all(target_arch = "arm", target_os = "none"))]
pub fn is_interrupt_context() -> bool {
    use core::arch::asm;
    let mut interrupt_number: u32;

    // # Safety
    //
    // - INPUTS: This does not use the existing value of any registers.
    // - OUTPUTS: This writes `r0` which is specified as an output.
    // - Options set:
    //   - nomem: We do not read or write memory.
    //   - nostack: This does not use the stack.
    //   - preserves_flags: This does not change flags.
    // - Options not set:
    //   - pure: not required
    //   - readonly: implied by nomem
    //   - noreturn: we do fall-through
    //   - att_syntax: not on arm
    //   - raw: not required
    unsafe {
        // IPSR[8:0] holds the currently active interrupt
        asm!(
            "
    mrs r0, ipsr
            ",
            out("r0") interrupt_number,
            options(nomem, nostack, preserves_flags)
        );
    }

    // If IPSR[8:0] is 0 then we are in thread mode. Otherwise an interrupt has
    // occurred and we are in some interrupt service routine.
    (interrupt_number & 0x1FF) != 0
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub fn is_interrupt_context() -> bool {
    unimplemented!()
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
#[macro_export]
#[doc(hidden)]
macro_rules! __linker_region_bounds {
    ($start_sym:literal, $end_sym:literal $(,)?) => {{
        // `literal` also matches non-string literals; reject at compile time.
        const _START_SYM: &str = $start_sym;
        const _END_SYM: &str = $end_sym;

        let start: *mut ::core::primitive::u8;
        let end: ::core::primitive::usize;

        // This assembly loads the addresses of `$start_sym` and `$end_sym`
        // from a local literal pool, as ARMv6-M lacks `movw`/`movt`. It cannot
        // fault unless code is execute-only; an unresolvable symbol is a
        // link-time error.
        //
        // The kernel's `claim_linker_region` macros model this block as
        // returning a pointer to a linker-created allocation, and document
        // the requirements on it. `asm!` is deliberately not wrapped in
        // `unsafe`, so that invoking this macro requires an `unsafe` context.
        //
        // Options:
        // - `pure`: the outputs are link-time constants, and in the kernel's
        //   model every invocation returns a pointer to the same allocation,
        //   so the compiler may merge or remove invocations.
        // - `nomem`: only reads memory defined by this assembly (its literal
        //   pool).
        // - `nostack`: uses no stack.
        // - `preserves_flags`: `ldr` and `b` modify no condition,
        //   saturation, or floating-point status flags.
        // - not `readonly`: superseded by `nomem`.
        // - not `noreturn`: control returns to the caller.
        // - not `raw`: the template uses `{start}` and `{end}` operands.
        // - not `may_unwind`: cannot unwind.
        ::core::arch::asm!(
            ::core::concat!("ldr {start}, =", $start_sym),
            ::core::concat!("ldr {end}, =", $end_sym),
            // Emit the literal pool here, as the default pool at the end of
            // the enclosing function may be out of `ldr` range.
            "b 1f",
            ".ltorg",
            "1:",
            start = out(reg) start,
            end = out(reg) end,
            options(pure, nomem, nostack, preserves_flags),
        );

        (start, end)
    }};
}

// Linker-script symbols only exist on bare-metal targets. Elsewhere, return a
// null region, which the kernel's `claim_linker_region` macros reject as
// `None`.
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
#[macro_export]
#[doc(hidden)]
macro_rules! __linker_region_bounds {
    ($start_sym:literal, $end_sym:literal $(,)?) => {{
        // `literal` also matches non-string literals; reject at compile time.
        const _START_SYM: &str = $start_sym;
        const _END_SYM: &str = $end_sym;

        (::core::ptr::null_mut::<::core::primitive::u8>(), 0_usize)
    }};
}

/// Bounds macro for the `claim_linker_region!` and `claim_linker_region_mut!`
/// macros in `kernel::utilities::helpers`.
///
/// Pass this macro's path to those macros instead of invoking it directly.
/// They document its behavior and safety requirements.
#[doc(inline)]
pub use crate::__linker_region_bounds as linker_region_bounds;
