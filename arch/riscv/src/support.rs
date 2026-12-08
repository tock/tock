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

#[cfg(riscv)]
#[macro_export]
#[doc(hidden)]
macro_rules! __linker_symbol_ptr {
    ($linker_sym:literal) => {{
        // The below assembly loads the symbol address of `$linker_sym` into
        // `address`.
        let address: *mut u8;

        // SAFETY: this RISC-V assembly is guaranteed to run only on RISC-V
        // targets, loads one constant into one output register, and has no
        // other side effects. It cannot fault at runtime; at worst it results
        // in a link-time error if the specified symbols cannot be resolved.
        //
        // This assembly is allowed to use linker relaxation, and it may rely on
        // `gp` being initialized correctly. It can only be called from Rust,
        // and the surrounding Rust relies on this invariant anyways.
        unsafe {
            ::core::arch::asm!(
                ::core::concat!("la {address_reg}, ", $linker_sym),
                address_reg = out(reg) address,
                options(pure, nomem, nostack, preserves_flags),
            );
        }

       ::core::option::Option::Some(address)
    }}
}

// On not riscv just don't do anything.
//
// This enables running `cargo check` on host to succeed.
#[cfg(not(riscv))]
#[macro_export]
#[doc(hidden)]
macro_rules! __linker_symbol_ptr {
    ($linker_sym:literal) => {{ ::core::option::Option::None::<*mut ::core::primitive::u8> }};
}

/// Retrieve a `Option<*mut u8>` from a linker symbol.
///
/// The macro internally uses RISC-V assembly to load the integer addresses of
/// both symbols *without* creating any intermediate dereferenceable Rust
/// objects over any parts of the memory region.
///
/// The macro may rely on the `gp` register to be initialized for linker
/// relaxations. It is only callable from Rust code, and all other Rust code may
/// equivalently rely on the `gp` register to be initialized.
pub use crate::__linker_symbol_ptr as linker_symbol_ptr;
