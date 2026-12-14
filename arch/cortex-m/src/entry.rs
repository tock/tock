// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Kernel entry point and the head of the Cortex-M vector table.
//!
//! The first two words of the Cortex-M vector table are the initial stack
//! pointer and the reset handler. The reset handler must eventually call the
//! board's kernel entry function, so these two entries are generated in the
//! board crate by [`tock_entry!`](crate::tock_entry). The chip crate provides the
//! rest of the vector table (exceptions starting at NMI, then the IRQs).
//!
//! The board passes its entry function to the macro by Rust path, and the
//! reset handler refers to it with `sym`, so the function can have any name
//! and does not need `#[no_mangle]`. The macro also checks the function's
//! type: one with the wrong ABI, or one that can return, does not compile.

/// Linker-provided symbols the generated vector table head refers to.
///
/// Not part of the public API: only [`tock_entry!`](crate::tock_entry) uses
/// these.
#[doc(hidden)]
pub mod __private {
    unsafe extern "C" {
        /// Initial stack pointer, defined by the Tock linker script.
        ///
        /// This is not a function. It is declared as one so it has the same
        /// type as the other vector table entries. It must never be called.
        pub fn _estack();
    }
}

/// Define the board's kernel entry point.
///
/// `tock_entry!(path::to::entry_fn)` generates the reset handler and the first
/// two vector table entries (initial stack pointer and reset handler), placed
/// in the `.vectors.entry` section, which the Tock linker script puts first in
/// flash. The reset handler initializes RAM and then calls `entry_fn`.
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
#[macro_export]
macro_rules! tock_entry {
    ($entry_fn:path) => {
        // Check that the entry function has the C ABI and never returns,
        // before the reset handler calls it below.
        const _: unsafe extern "C" fn() -> ! = $entry_fn;

        #[cfg(all(target_arch = "arm", target_os = "none"))]
        const _: () = {
            /// Reset handler: initialize RAM, then enter the kernel.
            ///
            /// # Safety
            ///
            /// ## `naked`
            ///
            /// - INPUTS: This does not use the existing value of any registers.
            /// - OUTPUTS: This does not return. The entry function is checked
            ///   above to have the C ABI and the `!` return type.
            /// - `udf` after the call faults instead of falling through into
            ///   whatever follows in flash if that check is ever bypassed.
            ///
            /// ## `no_mangle`
            ///
            /// Boards using this macro name `_tock_cortexm_reset_handler` as
            /// the ELF entry point with `ENTRY()` in their linker script.
            /// Nothing in Rust code refers to this name.
            #[unsafe(naked)]
            #[unsafe(no_mangle)]
            unsafe extern "C" fn _tock_cortexm_reset_handler() {
                ::core::arch::naked_asm!(
                    "
    bl {initialize_ram}
    bl {entry_fn}
    udf #0
                    ",
                    initialize_ram = sym $crate::initialize_ram,
                    entry_fn = sym $entry_fn,
                );
            }

            /// The first two entries of the Cortex-M vector table.
            ///
            /// ## `no_mangle`
            ///
            /// `cortexm::entry::vector_table_start()` refers to this
            /// symbol to find the start of the vector table. This macro and
            /// that function are the only users of the name.
            #[unsafe(link_section = ".vectors.entry")]
            #[used]
            #[unsafe(no_mangle)]
            static _TOCK_CORTEXM_VECTOR_TABLE_HEAD: [unsafe extern "C" fn(); 2] = [
                // Initial stack pointer
                $crate::entry::__private::_estack,
                // Reset handler
                _tock_cortexm_reset_handler,
            ];
        };
    };
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
unsafe extern "C" {
    /// Defined by [`tock_entry!`](crate::tock_entry) in the board crate.
    static _TOCK_CORTEXM_VECTOR_TABLE_HEAD: [unsafe extern "C" fn(); 2];
}

/// Address of the start of the vector table, for setting VTOR.
///
/// The board must use [`tock_entry!`](crate::tock_entry). If it does not, a
/// binary that calls this fails to link (undefined
/// `_TOCK_CORTEXM_VECTOR_TABLE_HEAD`), instead of silently producing a
/// vector table with the first two entries missing.
#[cfg(all(target_arch = "arm", target_os = "none"))]
pub fn vector_table_start() -> *const () {
    (&raw const _TOCK_CORTEXM_VECTOR_TABLE_HEAD).cast()
}

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
pub fn vector_table_start() -> *const () {
    unimplemented!()
}
