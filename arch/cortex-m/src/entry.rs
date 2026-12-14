// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Kernel entry point and the head of the Cortex-M vector table.
//!
//! The first two words of the Cortex-M vector table are the initial stack
//! pointer and the reset handler. The reset handler must eventually call the
//! board's kernel entry function, so these two entries are generated in the
//! board crate by [`tock_entry!`](crate::tock_entry). The chip crate provides
//! the rest of the vector table (exceptions starting at NMI, then the IRQs).
//!
//! The board passes its entry function to the macro by Rust path, and the
//! reset handler refers to it with `sym`, so the function can have any name
//! and does not need `#[no_mangle]`. The macro also checks the function's
//! type: one with the wrong ABI, or one that can return, does not compile.

/// Define the board's kernel entry point.
///
/// `tock_entry!(path::to::entry_fn)` generates, in a single `global_asm!`
/// block:
///
/// - The first two vector table entries (initial stack pointer and reset
///   handler), in the `.vectors.entry` section, which the Tock linker script
///   puts first in flash. Their address is the global label
///   `_tock_cortexm_vector_table`.
/// - The reset handler, `_tock_cortexm_reset_handler`, which initializes RAM
///   and then calls `entry_fn`.
///
/// `entry_fn` can have any name (boards conventionally use `main`) and must
/// have the type `unsafe extern "C" fn() -> !`. The macro checks this. The
/// function is referenced by path, not by symbol name, so it does not need
/// `#[no_mangle]`.
///
/// The chip crate must then provide only the remaining vector table entries
/// (NMI onwards), and must use
/// [`vector_table_start()`](crate::entry::vector_table_start) if it sets VTOR.
///
/// Use this macro exactly once per kernel binary. A second use is a link
/// error (duplicate symbol).
///
/// The board's linker script should set the ELF entry point to the generated
/// reset handler, before including `tock_kernel_layout.ld`:
///
/// ```text
/// ENTRY(_tock_cortexm_reset_handler)
/// ```
///
/// rust-lld uses the first `ENTRY()` it sees, so this overrides the one in
/// `tock_kernel_layout.ld`, which names `initialize_ram_jump_to_main` (and
/// would otherwise pull in that function and its `bl main`).
///
/// # Global symbols
///
/// The assembly defines two global labels, the only names this macro adds to
/// the binary's symbol table:
///
/// - `_tock_cortexm_vector_table`: read by
///   [`vector_table_start()`](crate::entry::vector_table_start).
/// - `_tock_cortexm_reset_handler`: named by the board's `ENTRY()`.
///
/// It also refers to `_estack`, the initial stack pointer, which the Tock
/// linker script defines.
#[macro_export]
macro_rules! tock_entry {
    ($entry_fn:path) => {
        // Check that the entry function has the C ABI and never returns,
        // before the reset handler calls it below.
        const _: unsafe extern "C" fn() -> ! = $entry_fn;

        // ### Safety
        //
        // The reset handler runs first after reset, with the stack pointer the
        // hardware loaded from the first vector table entry. It does not read
        // any other register. `initialize_ram` only uses `r0`-`r3` and returns
        // with `bx lr`. The entry function is checked above to have the C ABI
        // and the `!` return type, so it never returns; `udf` faults instead
        // of falling through into whatever follows in flash if that check is
        // ever bypassed.
        //
        // `.type %function` and `.thumb_func` mark the reset handler as a
        // Thumb function, so the linker sets bit 0 of its address in the
        // vector table, as the Cortex-M requires.
        #[cfg(all(target_arch = "arm", target_os = "none"))]
        ::core::arch::global_asm!(
            "
    .pushsection .vectors.entry, \"a\", %progbits
    .p2align 2
    .global _tock_cortexm_vector_table
_tock_cortexm_vector_table:
    .word _estack                       // Initial stack pointer
    .word _tock_cortexm_reset_handler   // Reset handler
    .popsection

    .pushsection .text._tock_cortexm_reset_handler, \"ax\", %progbits
    .p2align 1
    .global _tock_cortexm_reset_handler
    .type _tock_cortexm_reset_handler, %function
    .thumb_func
_tock_cortexm_reset_handler:
    bl {initialize_ram}
    bl {entry_fn}
    udf #0
    .size _tock_cortexm_reset_handler, . - _tock_cortexm_reset_handler
    .popsection
            ",
            initialize_ram = sym $crate::initialize_ram,
            entry_fn = sym $entry_fn,
        );
    };
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
unsafe extern "C" {
    /// The global label [`tock_entry!`](crate::tock_entry) defines at the
    /// start of the vector table. Only its address is used.
    static _tock_cortexm_vector_table: [u32; 2];
}

/// Address of the start of the vector table, for setting VTOR.
///
/// The board must use [`tock_entry!`](crate::tock_entry). If it does not, a
/// binary that calls this fails to link (undefined
/// `_tock_cortexm_vector_table`), instead of silently producing a vector table
/// with the first two entries missing.
#[cfg(all(target_arch = "arm", target_os = "none"))]
pub fn vector_table_start() -> *const () {
    (&raw const _tock_cortexm_vector_table).cast()
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub fn vector_table_start() -> *const () {
    unimplemented!()
}
