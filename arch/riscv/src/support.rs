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

#[cfg(riscv_bare_metal)]
#[macro_export]
#[doc(hidden)]
macro_rules! __linker_region_bounds {
    ($start_sym:literal, $end_sym:literal $(,)?) => {{
        // `literal` also matches non-string literals; reject at compile time.
        const _START_SYM: &str = $start_sym;
        const _END_SYM: &str = $end_sym;

        let start: *mut ::core::primitive::u8;
        let end: ::core::primitive::usize;

        // This assembly loads the addresses of `$start_sym` and `$end_sym`;
        // an unresolvable symbol is a link-time error. Linker relaxation may
        // make the loads `gp`-relative, which is safe because `_start`
        // initializes `gp` before any Rust code runs.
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
        // - `nomem`: `la` only computes addresses; it accesses no memory, so
        //   it cannot fault.
        // - `nostack`: uses no stack.
        // - `preserves_flags`: `la` modifies no floating-point or vector
        //   status registers.
        // - not `readonly`: superseded by `nomem`.
        // - not `noreturn`: control returns to the caller.
        // - not `raw`: the template uses `{start}` and `{end}` operands.
        // - not `may_unwind`: cannot unwind.
        ::core::arch::asm!(
            ::core::concat!("la {start}, ", $start_sym),
            ::core::concat!("la {end}, ", $end_sym),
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
#[cfg(not(riscv_bare_metal))]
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
