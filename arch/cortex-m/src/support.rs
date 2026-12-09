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

/// Marker requiring an `unsafe` context for [`claim_linker_region!`].
///
/// Called by every expansion of that macro, including the host stub, so that
/// invoking it always requires `unsafe`.
///
/// # Safety
///
/// Callers must uphold the safety requirements documented on
/// [`claim_linker_region!`].
#[doc(hidden)]
// Always inline this empty function so that it never becomes a real call.
#[inline(always)]
pub unsafe fn __claim_linker_region_unsafe() {}

#[cfg(all(target_arch = "arm", target_os = "none"))]
#[macro_export]
#[doc(hidden)]
macro_rules! __claim_linker_region {
    ($start_sym:literal, $end_sym:literal $(,)?) => {{
        // `literal` also matches non-string literals; reject at compile time.
        const _START_SYM: &str = $start_sym;
        const _END_SYM: &str = $end_sym;

        // Make invoking this macro require `unsafe`.
        $crate::support::__claim_linker_region_unsafe();

        let start: *mut ::core::primitive::u8;
        let end: ::core::primitive::usize;

        // This assembly loads the addresses of `$start_sym` and `$end_sym`
        // from a local literal pool, as ARMv6-M lacks `movw`/`movt`. It cannot
        // fault unless code is execute-only; an unresolvable symbol is a
        // link-time error.
        //
        // For the Rust abstract machine, we model this block as opaque code
        // which allocates the region `[start, end)` (see
        // `claim_linker_region`). In this model each invocation is a distinct
        // allocation, so this block must not be `pure`, which would let the
        // compiler merge or remove invocations.
        //
        // SAFETY: the caller upholds the requirements of `claim_linker_region`.
        unsafe {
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
                options(nostack, preserves_flags),
            );
        }

        (start, end)
    }};
}

// Linker-script symbols only exist on bare-metal targets. Elsewhere, return a
// null region, which the kernel's `slice_from_linker_region` functions reject
// as `None`.
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
#[macro_export]
#[doc(hidden)]
macro_rules! __claim_linker_region {
    ($start_sym:literal, $end_sym:literal $(,)?) => {{
        // `literal` also matches non-string literals; reject at compile time.
        const _START_SYM: &str = $start_sym;
        const _END_SYM: &str = $end_sym;

        // Make invoking this macro require `unsafe`.
        $crate::support::__claim_linker_region_unsafe();

        (::core::ptr::null_mut::<::core::primitive::u8>(), 0_usize)
    }};
}

/// Claim the memory region between two linker symbols.
///
/// Returns `(start, end)`, where `start: *mut u8` is the address of
/// `$start_sym` and `end: usize` is the address of `$end_sym`, or
/// `(null, 0)` on non-bare-metal targets. Most users should pass this to the
/// kernel's `slice_from_linker_region` functions, which check these bounds
/// and return a slice.
///
/// For the Rust abstract machine, we model this macro as opaque code which
/// allocates the region `[start, end)` and returns a pointer with fresh
/// provenance for exactly that region, as a foreign function returning newly
/// allocated memory would. No memory is reserved at runtime. If `start` is
/// null, `end < start`, or `end - start > isize::MAX`, the model allocates
/// nothing and `start` must not be used to access memory.
///
/// The returned memory may be uninitialized.
///
/// # Safety
///
/// This macro must be invoked in an `unsafe` context. Callers must ensure that,
/// for the rest of the program:
///
/// - nothing else uses the region `[$start_sym, $end_sym)`, including other
///   Rust allocations, other regions from this macro, hardware, and other
///   software, and
/// - the region is readable.
///
/// If the region is not writable, the allocation is read-only and must not be
/// written.
#[doc(inline)]
pub use crate::__claim_linker_region as claim_linker_region;
