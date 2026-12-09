// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Core low-level operations.

use crate::csr::{CSR, mstatus::mstatus};

#[cfg(riscv)]
#[inline(always)]
/// NOP instruction
pub fn nop() {
    use core::arch::asm;
    unsafe {
        asm!("nop", options(nomem, nostack, preserves_flags));
    }
}

#[cfg(riscv)]
#[inline(always)]
/// Wait For Interrupt (WFI) instruction.
pub unsafe fn wfi() {
    use core::arch::asm;
    asm!("wfi", options(nomem, nostack));
}

/// Single-core critical section operation
pub fn with_interrupts_disabled<F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    // Read the mstatus MIE field and disable machine mode interrupts
    // atomically
    //
    // The result will be the original value of [`mstatus::mie`],
    // shifted to the proper position in [`mstatus`].
    let original_mie: usize = CSR
        .mstatus
        .read_and_clear_bits(mstatus::mie.mask << mstatus::mie.shift)
        & mstatus::mie.mask << mstatus::mie.shift;

    // Machine mode interrupts are disabled, execute the (uninterruptible)
    // function
    let res = f();

    // If [`mstatus::mie`] was set before, set it again. Otherwise,
    // this function will be a nop.
    CSR.mstatus.read_and_set_bits(original_mie);

    res
}

// Mock implementations for tests on Travis-CI.
#[cfg(not(riscv))]
pub fn nop() {
    unimplemented!()
}

#[cfg(not(riscv))]
pub unsafe fn wfi() {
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

#[cfg(riscv_bare_metal)]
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
        // without accessing memory, so it cannot fault; an unresolvable
        // symbol is a link-time error. Linker relaxation may make the loads
        // `gp`-relative, which is safe because `_start` initializes `gp`
        // before any Rust code runs.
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
                ::core::concat!("la {start}, ", $start_sym),
                ::core::concat!("la {end}, ", $end_sym),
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
#[cfg(not(riscv_bare_metal))]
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
