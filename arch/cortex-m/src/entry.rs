// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Set the kernel entry point and the head of the Cortex-M vector table.
//!
//! The first two words of the Cortex-M vector table are the initial stack
//! pointer and the reset handler. The reset handler must eventually call the
//! board's kernel entry function, so these two entries are generated in the
//! board crate by [`tock_entry!`](crate::tock_entry). The chip crate provides
//! the rest of the vector table.

/// Define the board's kernel entry point and create the first two vector table
/// entries.
///
/// This macro allows boards to define their `main()` function, and then creates
/// the assembly block needed to call that main function. It enforces the type
/// signature on main and avoids unnecessary global symbols and `no_mangle` use.
///
/// # Output
///
/// This macro essentially creates the following code. However, it does so with
/// `global_asm!()` to avoid unsafe Rust constructs (like `no_mangle`) that have
/// difficult-to-discharge safety requirements.
///
/// ```rust,ignore
/// #[cfg_attr(link_section = ".vectors.entry")]
/// pub static VECTORS: [unsafe extern "C" fn(); 2] = [
///     initial_stack_pointer, // Initial Stack Pointer
///     tock_reset_handler,    // Reset Handler
/// ];
///
/// fn tock_reset_handler(main: fn() -> !) -> ! {
///     cortex_m::initialize_ram();
///     main()
/// }
///
/// // Helper function to get the address of the vector table.
/// fn get_vector_table_ptr() -> *const () {
///     (&raw const VECTORS).cast()
/// }
/// ```
///
/// # Usage
///
/// ```rust,ignore
/// cortexm::tock_entry!(main);
/// ```
#[macro_export]
macro_rules! tock_entry {
    ($entry_fn:path) => {
        // Ensure `main()` has type signature `fn main() -> !`. Otherwise
        // fail to compile.
        const _: unsafe extern "C" fn() -> ! = $entry_fn;

        // SAFETY: This complies with the asm safety requirements:
        // - INPUTS: No registers are used as inputs.
        // - OUTPUTS: This does not directly write any registers. All registers
        //   set by called functions will be restored by those functions.
        // - Options set:
        //   - noreturn: This will not fall through: main() does not return,
        //     and worst case the `udf` instruction will hardfault.
        // - Options not set:
        //   - nomem: Function calls will use memory.
        //   - nostack: Function calls will use the stack.
        //   - preserves_flags: Function calls will likely set flags.
        //   - pure: Function calls will likely have side effects.
        //   - readonly: Function calls will write memory
        //   - att_syntax: not on arm
        //   - raw: not required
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
            options(noreturn),
        );

        // Create a helper function to get the address of the vector table.

        /// Start of this kernel's vector table (the two entries above, then the
        /// chip's exception and IRQ entries), for setting VTOR.
        #[cfg(all(target_arch = "arm", target_os = "none"))]
        fn get_vector_table_ptr() -> *const () {
            // SAFETY: The `global_asm!()` block in this macro defines this
            // symbol with this type.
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
