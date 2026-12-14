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
///   puts first in flash. Their address is the label
///   `cortexm_vector_table`.
/// - The reset handler, `tock_reset_handler`, which initializes RAM
///   and then calls `entry_fn`.
///
/// It also generates, in the board crate, `fn get_vector_table_ptr() -> *const
/// ()`, which returns the start of the vector table. A board that should set
/// VTOR (for example because it may be started by a bootloader) passes this to
/// [`initialize_vector_table()`](crate::entry::initialize_vector_table) at the
/// start of `entry_fn`.
///
/// `entry_fn` can have any name (boards conventionally use `main`) and must
/// have the type `unsafe extern "C" fn() -> !`. The macro checks this. The
/// function is referenced by path, not by symbol name, so it does not need
/// `#[no_mangle]`.
///
/// The chip crate must then provide only the remaining vector table entries
/// (NMI onwards).
///
/// Use this macro exactly once per kernel binary. A second use is a link
/// error (duplicate symbol).
///
/// The board's linker script should set the ELF entry point to the generated
/// reset handler, before including `tock_kernel_layout.ld`:
///
/// ```text
/// ENTRY(tock_reset_handler)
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
/// - `cortexm_vector_table`: read only by the generated
///   `get_vector_table_ptr()`. It is global so the Rust reference to it
///   resolves at link time, but nothing outside this macro's expansion uses
///   it.
/// - `tock_reset_handler`: named by the board's `ENTRY()`.
///
/// It also refers to `_estack`, the initial stack pointer, which the Tock
/// linker script defines.
#[macro_export]
macro_rules! tock_entry {
    ($entry_fn:path) => {
        // Ensure `main()` has type signature `fn main() -> !`. Otherwise
        // fail to compile.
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
    // Create the first two entries of the vector table.
    //
    // The chip crate owns the remaining entries, but the first two, specifically
    // index 1, need to be set by the board to specify which code runs after reset.
    //
    // Vector table:
    // ```
    // vectors[0] = Initial Stack Pointer
    // vectors[1] = Reset Handler
    // ```
    //
    // This must be the first thing in the text section, so its section is defined
    // as `.vectors.entry`.
    .pushsection .vectors.entry, \"a\", %progbits
    .p2align 2
    .global cortexm_vector_table
cortexm_vector_table:
    .word _estack                     // Initial stack pointer
    .word tock_reset_handler          // Reset handler
    .popsection

    // Create the reset handler code itself.
    //
    // This assembly is what the reset handler vector table entry points to.
    .pushsection .text.tock_reset_handler, \"ax\", %progbits
    .p2align 1
    .global tock_reset_handler
    .type tock_reset_handler, %function
    .thumb_func

tock_reset_handler:
    bl {initialize_ram}               // initialize_ram(); Must happen before any Rust code.
    bl {entry_fn}                     // main(); Run the actual kernel.
    udf #0                            // main() does not return, but be defensive. Hardfault.

    .size tock_reset_handler, . - tock_reset_handler
    .popsection
            ",
            initialize_ram = sym $crate::initialize_ram,
            entry_fn = sym $entry_fn,
        );

        // Create a helper function to get the address of the vector table.

        /// Start of this kernel's vector table (the two entries above, then the
        /// chip's exception and IRQ entries), for setting VTOR.
        #[cfg(all(target_arch = "arm", target_os = "none"))]
        fn get_vector_table_ptr() -> *const () {
            unsafe extern "C" {
                /// Defined by the `global_asm!` above. Only its address is
                /// used.
                static cortexm_vector_table: [u32; 2];
            }
            (&raw const cortexm_vector_table).cast()
        }

        #[cfg(not(all(target_arch = "arm", target_os = "none")))]
        fn get_vector_table_ptr() -> *const () {
            unimplemented!()
        }
    };
}

/// Explicitly tell the core where Tock's vector table is located, by setting
/// VTOR.
///
/// If Tock is the only thing on the chip then this is effectively a no-op. If,
/// however, there is a bootloader present then we want to ensure that the
/// vector table is set correctly for Tock. The bootloader _may_ set this for
/// us, but it may not so that any errors early in the Tock boot process trap
/// back to the bootloader. Only the board knows whether a bootloader may be
/// present, so the board calls this, early in its entry function:
///
/// ```rust,ignore
/// unsafe { cortexm4::entry::initialize_vector_table(get_vector_table_ptr()) };
/// ```
///
/// Only for cores that implement VTOR (all ARMv7-M and ARMv8-M cores; it is
/// optional on ARMv6-M).
///
/// # Safety
///
/// `vector_table` must be the start of this kernel's complete vector table:
/// the value returned by the `get_vector_table_ptr()` that
/// [`tock_entry!`](crate::tock_entry) generates. From then on, the core
/// dispatches every exception and interrupt through that table.
pub unsafe fn initialize_vector_table(vector_table: *const ()) {
    // ### Safety
    //
    // The caller guarantees `vector_table` is the start of a complete, valid
    // vector table.
    unsafe {
        crate::scb::set_vector_table_offset(vector_table);
    }
}
