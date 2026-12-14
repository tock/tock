// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Helper functions and macros.
//!
//! These are various utility functions and macros that are useful throughout
//! the Tock kernel and are provided here for convenience.
//!
//! The macros are exported through the top level of the `kernel` crate.

/// Create an object with the given capabilities.
///
/// ```
/// # use kernel::capabilities::{ProcessManagementCapability, MemoryAllocationCapability};
/// # use kernel::create_capability;
/// let process_mgmt_cap = create_capability!(ProcessManagementCapability);
/// let unified_cap = create_capability!(ProcessManagementCapability, MemoryAllocationCapability);
/// ```
///
/// This helper macro cannot be called from `#![forbid(unsafe_code)]` crates,
/// and is used by trusted code to generate a capability that it can either use
/// or pass to another module.
///
/// # Safety
///
/// This macro can only be used in a context that is allowed to use
/// `unsafe`. Specifically, an internal `allow(unsafe_code)` directive
/// will conflict with any `forbid(unsafe_code)` at the crate or block
/// level.
///
/// ```compile_fail
/// # use kernel::capabilities::ProcessManagementCapability;
/// # use kernel::create_capability;
/// #[forbid(unsafe_code)]
/// fn untrusted_fn() {
///     let process_mgmt_cap = create_capability!(ProcessManagementCapability);
/// }
/// ```
#[macro_export]
macro_rules! create_capability {
    ($($T:ty),+) => {{
        #[allow(unsafe_code)]
        struct Cap(());
        $(
            // SAFETY: `$T`'s safety contract only requires that capabilities
            // be created in a context permitted to use `unsafe`. The
            // `#[allow(unsafe_code)]` above discharges that: it conflicts
            // with any `forbid(unsafe_code)` at the crate or block level, so
            // this expansion only compiles where `unsafe` is permitted.
            unsafe impl $T for Cap {}
        )*
        Cap(())
    }};
}

/// Create a struct that implements the given capability traits.
///
/// Unlike [`create_capability!`], this macro creates an instance of a struct
/// with a visibly named type. Use this when you need to name the capability
/// type, such as when passing it to a component's static buffer macro.
///
/// # Usage Example
///
/// ```ignore
/// # use kernel::capabilities::ProcessManagementCapability;
/// # use kernel::create_typed_capability;
///
/// create_typed_capability!(proc_cap, ProcCapForManager: ProcessManagementCapability);
///
/// let manager = components::manager::ManagerComponent::new(
///     board_kernel,
///     mux_alarm,
///     proc_cap,
/// )
/// .finalize(components::manager_component_static!(
///     AlarmHw,
///     ProcCapForManager,
/// ));
/// ```
///
/// # Difference from `create_capability!()`
///
/// `create_typed_capability!()` creates a visibly named type, whereas
/// [`create_capability!`] does not. If possible, use [`create_capability!`].
/// However, for components that need to name the type for static constructors,
/// use `create_typed_capability!()` to create the struct that is used in that
/// macro expansion and in the component `finalize()` method.
///
/// # Supporting Multiple Capabilities
///
/// Some type signatures require multiple capabilities. This macro supports
/// declaring multiple capabilities. For example:
///
/// ```
/// kernel::create_typed_capability!(process_console_cap, ProcessConsoleCap:
///     kernel::capabilities::ProcessManagementCapability,
///     kernel::capabilities::ProcessStartCapability
/// );
/// ```
///
/// # Restrictions
///
/// This helper macro cannot be called from `#![forbid(unsafe_code)]` crates,
/// and is used by trusted code to generate a capability type.
///
/// # Safety
///
/// This macro can only be used in a context that is allowed to use `unsafe`.
/// Specifically, an internal `allow(unsafe_code)` directive will conflict with
/// any `forbid(unsafe_code)` at the crate or block level.
#[macro_export]
macro_rules! create_typed_capability {
    ($var:ident, $type:ident: $($T:path),+ $(,)?) => {
        // In plain macros, there's not an ergonomic way to construct a new
        // identifier for the module name, but we do need unique module name.
        // Modules and structs share the same namespace, so we can't use
        // `mod $type` here, but _variables_ exist in a separate namespace,
        // so we can use the variable name as a module name.
        //
        // The implication of this design is that something in the same scope
        // of this macro _could_ write
        //     unsafe { $type::__new_only_for_use_in_macro() }
        // to mint another capability, but doing so requires both an unsafe
        // block and use of an obviously wrong method name.
        mod $var {
            // Bring the invocation site's surrounding module into scope, so
            // `$T` arguments can be given as bare names brought in by a
            // local `use`, not just fully-qualified paths. This is often
            // unused (most call sites already use fully-qualified paths),
            // hence the `allow`.
            #[allow(unused_imports)]
            use super::*;

            // Prevent creation by anything external.
            pub struct $type(());

            // Implement specified capabilities.
            $(
                // SAFETY: `$T`'s safety contract only requires that
                // capabilities be created in a context permitted to use
                // `unsafe`. The `allow(unsafe_code)` below discharges that:
                // it conflicts with any `forbid(unsafe_code)` at the crate
                // or block level.
                #[allow(unsafe_code)]
                unsafe impl $T for $type {}
            )*

            impl $type {
                // Mark the constructor unsafe to prevent non-obvious use.
                #[doc(hidden)]
                pub unsafe fn __new_only_for_use_in_macro() -> Self {
                    $type(())
                }
            }
        }
        // Import the type name to the current scope
        use $var::$type;

        // Create one instance of the capability.
        //
        // SAFETY: this is the macro's own single, controlled call to the
        // gated constructor above.
        let $var = unsafe { $type::__new_only_for_use_in_macro() };
    };
}

/// Define a struct type that implements the given capability traits.
///
/// Unlike [`create_capability!`] or [`create_typed_capability!`], this macro
/// only defines a visibly named type, it does not create any instances.
/// Use this when you need to name the capability type across scope boundaries.
///
/// Use `mint_defined_capability!` to create an instance. Note: You can only
/// mint capabilities in the module that defines this type, or in a descendant
/// of that module.
///
/// This macro is intended to be used at module level scope (i.e. not in a
/// code block), since minting requires naming the type across a scope
/// boundary.
///
/// # Usage Example
///
/// ```
/// # use kernel::capabilities::ProcessManagementCapability;
/// # use kernel::define_capability_type;
///
/// define_capability_type!(ProcCapForManager: ProcessManagementCapability);
/// ```
///
/// # Restrictions
///
/// This helper macro cannot be called from `#![forbid(unsafe_code)]` crates,
/// and is used by trusted code to define a capability type.
///
/// # Safety
///
/// This macro can only be used in a context that is allowed to use `unsafe`.
/// Specifically, an internal `allow(unsafe_code)` directive will conflict with
/// any `forbid(unsafe_code)` at the crate or block level.
#[macro_export]
macro_rules! define_capability_type {
    ($type:ident: $($T:path),+ $(,)?) => {
        /// Publicly nameable type for capabilities.
        pub struct $type {
            // Make it obvious that this should not be directly constructed.
            _not_for_public_construction: (),
        }

        // Implement specified capabilities.
        $(
            // SAFETY: `$T`'s safety contract only requires that capabilities
            // be created in a context permitted to use `unsafe`. The
            // `allow(unsafe_code)` below discharges that: it conflicts with
            // any `forbid(unsafe_code)` at the crate or block level.
            #[allow(unsafe_code)]
            unsafe impl $T for $type {}
        )*

        impl $type {
            // Mark the constructor unsafe to prevent non-obvious use.
            //
            // Must not be `pub` to prevent external users. Note this is not
            // airtight: anything in the same module (or a descendant module)
            // as this type definition _could_ write
            //     unsafe { $type::__macro_only_capability_creator() }
            // to mint another capability, but doing so requires both an
            // unsafe block and use of an obviously-not-public method name.
            #[doc(hidden)]
            unsafe fn __macro_only_capability_creator() -> Self {
                Self { _not_for_public_construction: () }
            }
        }
    };
}

/// Create an instance of a capability type defined by [`define_capability_type!`].
///
/// Use this to create one instance of a capability previously declared via
/// [`define_capability_type`]. Note: You can only mint capabilities in the
/// module that defines this type, or in a descendant of that module.
///
/// # Usage Example
///
/// ```ignore
/// # use kernel::mint_defined_capability;
///
/// let proc_cap = unsafe { mint_defined_capability!(ProcCapForManager) };
/// ```
///
/// # Restrictions
///
/// This macro invokes an `unsafe` function. Callers must wrap use of this
/// macro in `unsafe` to assert they are trusted to mint a capability.
// Note: Ultimately, this is just a wrapper around a function call, and does
// not _need_ to be in a macro per se. However, minting capabilities is a
// highly sensitive operation, and encapsulating this in a macro helps code
// review spot this directly as the creation of a capability, which may be less
// apparent when just constructing an arbitrarily named struct.
#[macro_export]
macro_rules! mint_defined_capability {
    ($type:ident) => {
        $type::__macro_only_capability_creator()
    };
}

/// Count the number of passed expressions.
///
/// Useful for constructing variable sized arrays in other macros.
/// Taken from the Little Book of Rust Macros.
///
/// ```ignore
/// use kernel:count_expressions;
///
/// let count: usize = count_expressions!(1+2, 3+4);
/// ```
#[macro_export]
macro_rules! count_expressions {
    () => (0usize);
    ($head:expr $(,)?) => (1usize);
    ($head:expr, $($tail:expr),* $(,)?) => (1usize + count_expressions!($($tail),*));
}

/// Executables must specify their stack size by using the `stack_size!` macro.
///
/// It takes a single argument, the desired stack size in bytes. Example:
/// ```
/// kernel::stack_size!{0x1000}
/// ```
// stack_size works by putting a symbol equal to the size of the stack in the
// .stack_buffer section. The linker script uses the .stack_buffer section to
// size the stack.
#[macro_export]
macro_rules! stack_size {
    {$size:expr} => {
        /// Size to allocate for the stack.
        ///
        /// This creates a static buffer inserted into the `.stack_buffer`
        /// section that the linker script picks up and places at the correct
        /// location in RAM.
        ///
        /// This section attribute is only applied when targeting bare-metal
        /// (`target_os = "none"`). Host builds (e.g. tests, clippy, doc) use
        /// object formats (Mach-O, PE, ...) that reject a bare section name
        /// like this, yielding errors such as: `mach-o section specifier
        /// requires a segment and section separated by a comma`.
        #[cfg_attr(target_os = "none", unsafe(link_section = ".stack_buffer"))]
        #[unsafe(no_mangle)]
        static mut STACK_MEMORY: [u8; $size] = [0; $size];
    }
}

/// Initialize all fields of a `MaybeUninit<T>` struct.
///
/// Use this macro to guarantee that all fields in `T` are initialized.
///
/// Instead of the normal code, which would look like this:
///
/// ```rust,ignore
/// let process_uninit: &mut MaybeUninit<ProcessStandard<C, D>> =
///     unsafe { &mut *process_struct_memory_location };
///
/// let process_uptr = process_uninit.as_mut_ptr();
///
/// unsafe {
///     (&raw mut (*process_uptr).kernel).write(kernel);
///     (&raw mut (*process_uptr).chip).write(chip);
///     ...
/// }
/// ```
///
/// which has the limitation that if not every field is set, then this code is
/// unsafe. With this macro, the code looks like this:
///
/// ```rust,ignore
/// let process_uninit: &mut MaybeUninit<ProcessStandard<C, D>> =
///     unsafe { &mut *process_struct_memory_location };
///
/// unsafe {
///     init_uninit_struct!(process_uninit => ProcessStandard<C, D> {
///         kernel: kernel,
///         chip: chip,
///         ...
///     });
/// }
/// ```
///
/// If not every field is set then there will be a compiler error.
///
/// # Implementation
///
/// This macro creates a fake implementation of the struct `T` and then
/// populates all of the provided fields. This allows the normal Rust compiler
/// to check that all fields are actually set.
///
/// The generated code looks something like this:
///
/// ```rust,ignore
/// #[allow(unreachable_code)]
/// if false {
///     let _: ProcessStandard<C, D> = ProcessStandard {
///         kernel: ::core::panicking::panic("not yet implemented"),
///         chip: ::core::panicking::panic("not yet implemented"),
///         ...
///     };
/// }
/// ```
///
/// Using `todo!()` avoids any issues with the borrow checker. However, using
/// `todo!()` causes the `diverging_sub_expression` clippy lint to trigger.
/// Since we are doing this intentionally, we manually ignore the
/// `diverging_sub_expression` lint.
///
/// # Safety
///
/// The struct to be initialized needs to be correctly allocated and all fields
/// need to be correctly aligned.
#[macro_export]
macro_rules! init_uninit_struct {
    (@field $field:ident : $value:expr) => {
        $value
    };

    (@field $field:ident) => {
        $field
    };

    ( $s: expr => $t: ident < $($gen:tt),* > { $( $field:ident : $value:expr ),* $(,)? } ) => {
        #[allow(unreachable_code)]
        #[allow(clippy::diverging_sub_expression)]
        if false {
            let _: $t<$($gen),*> = $t {
                $( $field: todo!() ),*
            };
        }

        let s = $s.as_mut_ptr();
        $(
            (&raw mut (*s).$field).write(init_uninit_struct!(@field $field : $value));
        )*
    };
}

/// Check linker region bounds and return the region's length.
fn linker_region_len(start: *mut u8, end: usize) -> Option<usize> {
    // References to slices must be non-null, even when empty.
    if start.is_null() {
        return None;
    }

    let len = end.checked_sub(start.addr())?;
    if len > isize::MAX as usize {
        return None;
    }

    Some(len)
}

/// Implementation of [`claim_linker_region_mut!`]; do not call directly.
///
/// # Safety
///
/// `(start, end)` must come from an architecture bounds macro invoked by
/// [`claim_linker_region_mut!`], with that macro's requirements upheld.
#[doc(hidden)]
pub unsafe fn __slice_from_linker_region_mut(
    (start, end): (*mut u8, usize),
) -> Option<&'static mut [core::mem::MaybeUninit<u8>]> {
    let len = linker_region_len(start, end)?;
    // SAFETY: `linker_region_len` checked that `start` is non-null and `len`
    // is at most `isize::MAX`, and `MaybeUninit<u8>` has alignment 1 and no
    // validity requirements. In the model of `claim_linker_region!`, `start`
    // carries provenance for an allocation of exactly `[start, end)` created
    // by the linker, which the caller ensures is readable, writable, and
    // accessed by nothing else for the rest of the program.
    Some(unsafe { core::slice::from_raw_parts_mut(start.cast(), len) })
}

/// Implementation of [`claim_linker_region!`]; do not call directly.
///
/// # Safety
///
/// `(start, end)` must come from an architecture bounds macro invoked by
/// [`claim_linker_region!`], with that macro's requirements upheld.
#[doc(hidden)]
pub unsafe fn __slice_from_linker_region(
    (start, end): (*mut u8, usize),
) -> Option<&'static [core::cell::UnsafeCell<core::mem::MaybeUninit<u8>>]> {
    let len = linker_region_len(start, end)?;
    // SAFETY: `linker_region_len` checked that `start` is non-null and `len`
    // is at most `isize::MAX`, and `UnsafeCell<MaybeUninit<u8>>` has
    // alignment 1 and no validity requirements. In the model of
    // `claim_linker_region!`, `start` carries provenance for an allocation of
    // exactly `[start, end)` created by the linker, which the caller ensures
    // is readable for the rest of the program, and accessed by nothing else
    // except through pointers derived from these cells. `from_raw_parts`
    // permits mutation inside an `UnsafeCell`.
    Some(unsafe { core::slice::from_raw_parts(start.cast_const().cast(), len) })
}

#[macro_export]
#[doc(hidden)]
macro_rules! __claim_linker_region {
    ($start_sym:literal, $end_sym:literal, $($bounds:ident)::+ $(,)?) => {{
        // `literal` also matches non-string literals; reject at compile time.
        const _START_SYM: &str = $start_sym;
        const _END_SYM: &str = $end_sym;

        $crate::utilities::helpers::__slice_from_linker_region(
            $($bounds)::+!($start_sym, $end_sym),
        )
    }};
}

#[macro_export]
#[doc(hidden)]
macro_rules! __claim_linker_region_mut {
    ($start_sym:literal, $end_sym:literal, $($bounds:ident)::+ $(,)?) => {{
        // `literal` also matches non-string literals; reject at compile time.
        const _START_SYM: &str = $start_sym;
        const _END_SYM: &str = $end_sym;

        $crate::utilities::helpers::__slice_from_linker_region_mut(
            $($bounds)::+!($start_sym, $end_sym),
        )
    }};
}

/// Claim the memory region between two linker symbols as a slice of cells.
///
/// Returns `Some(&'static [UnsafeCell<MaybeUninit<u8>>])` over
/// `[$start_sym, $end_sym)`, or `None` if the start address is null,
/// `$end_sym` precedes `$start_sym`, or the region is longer than
/// `isize::MAX` bytes. On targets without linker-script symbols (e.g. host
/// builds), returns `None`.
///
/// The third argument is the path of the architecture's bounds macro, such
/// as `rv32i::support::linker_region_bounds`.
///
/// Use this macro for memory that may be written from outside Rust, such as
/// flash written by a flash controller. Use [`claim_linker_region_mut!`] for
/// memory that is accessed only through Rust references, such as RAM.
///
/// # Model
///
/// For the Rust abstract machine, we model `[$start_sym, $end_sym)` as an
/// allocation that exists for the whole program, like a `static` defined
/// outside Rust. We model the bounds macro's `asm!` block as opaque code
/// which returns a pointer to that allocation, as a foreign function
/// returning a pointer to a foreign `static` would. This macro then borrows
/// the allocation through that pointer, as cells, for the rest of the
/// program, like a foreign `static` with interior mutability. We model
/// accesses from outside Rust, such as by a flash controller, as opaque code
/// given a pointer derived from those cells. The allocation is mutable even
/// if the CPU cannot store to it: a flash controller, for example, can still
/// change its contents.
///
/// Bytes written before the program started, such as data placed by the
/// linker or applications written to flash, are initialized; other bytes are
/// uninitialized. This macro makes no claim about which bytes are which, so
/// it returns `MaybeUninit<u8>`. Callers can use context, such as the linker
/// script or a TBF header's length, to `assume_init` the parts of the slice
/// they know to be initialized.
///
/// # Usage
///
/// ```ignore
/// // SAFETY: <explain how the requirements of `claim_linker_region!` are
/// // upheld>
/// let app_flash: &'static [UnsafeCell<MaybeUninit<u8>>] = unsafe {
///     kernel::utilities::helpers::claim_linker_region!(
///         "_sapps",
///         "_eapps",
///         rv32i::support::linker_region_bounds,
///     )
/// }
/// .expect("App flash region is invalid");
/// ```
///
/// # Safety
///
/// This macro must be invoked in an `unsafe` context. Callers must ensure that,
/// for the rest of the program:
///
/// - nothing else accesses the region `[$start_sym, $end_sym)`, including
///   other Rust allocations, other claimed regions, hardware, and other
///   software, except through pointers derived from the returned cells, and
/// - the region is readable.
///
/// # Bounds macros
///
/// Each architecture provides a bounds macro, which this macro and
/// [`claim_linker_region_mut!`] invoke as `bounds!($start_sym, $end_sym)`.
/// Its expansion must evaluate to `(start, end)`, where `start: *mut u8` is
/// the address of `$start_sym` and `end: usize` is the address of `$end_sym`,
/// and it must:
///
/// - on targets with linker-script symbols, load both addresses in one `asm!`
///   block that accesses no memory outside itself, with `start` as a
///   pointer-typed output that never passes through an integer;
/// - not wrap that block in `unsafe`, so that invoking the bounds macro
///   requires an `unsafe` context; and
/// - on other targets, evaluate to `(null_mut(), 0)`.
///
/// Such a block may be `pure` and `nomem`: in the model above, every
/// invocation returns a pointer to the same allocation, and the block
/// accesses no memory outside itself.
#[doc(inline)]
pub use crate::__claim_linker_region as claim_linker_region;

/// Claim the memory region between two linker symbols as a mutable slice.
///
/// This is the mutable counterpart of [`claim_linker_region!`], with the same
/// arguments, return conditions, and bounds macros. It has the same model,
/// except that it borrows the allocation exclusively, as
/// `&'static mut [MaybeUninit<u8>]`, rather than as cells. Use it for memory
/// that is accessed only through Rust references, such as RAM.
///
/// # Usage
///
/// ```ignore
/// // SAFETY: <explain how the requirements of `claim_linker_region_mut!` are
/// // upheld>
/// let app_memory: &'static mut [MaybeUninit<u8>] = unsafe {
///     kernel::utilities::helpers::claim_linker_region_mut!(
///         "_sappmem",
///         "_eappmem",
///         rv32i::support::linker_region_bounds,
///     )
/// }
/// .expect("App memory region is invalid");
/// ```
///
/// # Safety
///
/// This macro must be invoked in an `unsafe` context. Callers must ensure that,
/// for the rest of the program:
///
/// - nothing else accesses the region `[$start_sym, $end_sym)`, including
///   other Rust allocations, other claimed regions, hardware, and other
///   software, and
/// - the region is readable and writable.
#[doc(inline)]
pub use crate::__claim_linker_region_mut as claim_linker_region_mut;

/// Reinterpret a `&mut usize` as a `&mut u32` (32-bit targets) or `&mut u64`
/// (64-bit targets).
///
/// This is useful for architectures (e.g. RISC-V) that store syscall/upcall
/// register arguments as `usize` so that a single struct definition can serve
/// both 32-bit and 64-bit targets, but need to pass register-width-specific
/// (`u32`/`u64`) references into TRD-defined encode/decode functions.
///
/// This is a plain function, not a macro, on purpose: the conversion is only
/// sound behind a real function-call boundary.
#[cfg(target_pointer_width = "32")]
pub fn usize_as_native_mut(val: &mut usize) -> &mut u32 {
    let ptr = core::ptr::from_mut::<usize>(val);
    // SAFETY: We are guaranteed to be on a 32-bit platform, so a `usize` is
    // the same size and alignment as a `u32`, and `val` is guaranteed to be
    // initialized to some value.
    unsafe { &mut *ptr.cast::<u32>() }
}

/// Reinterpret a `&mut usize` as a `&mut u32` (32-bit targets) or `&mut u64`
/// (64-bit targets).
///
/// This is a plain function, not a macro, on purpose: the conversion is only
/// sound behind a real function-call boundary.
#[cfg(target_pointer_width = "64")]
pub fn usize_as_native_mut(val: &mut usize) -> &mut u64 {
    let ptr = core::ptr::from_mut::<usize>(val);
    // SAFETY: We are guaranteed to be on a 64-bit platform, so a `usize` is
    // the same size and alignment as a `u64`, and `val` is guaranteed to be
    // initialized to some value.
    unsafe { &mut *ptr.cast::<u64>() }
}

/// Compute a POSIX-style CRC32 checksum of a slice.
///
/// Online calculator: <https://crccalc.com/>
pub fn crc32_posix(b: &[u8]) -> u32 {
    let mut crc: u32 = 0;

    for c in b {
        crc ^= (*c as u32) << 24;

        for _i in 0..8 {
            if crc & (0b1 << 31) > 0 {
                crc = (crc << 1) ^ 0x04c11db7;
            } else {
                crc <<= 1;
            }
        }
    }
    !crc
}

#[cfg(test)]
mod miri_tests {
    use core::cell::UnsafeCell;
    use core::mem::MaybeUninit;

    const LEN: usize = 16;

    /// Stand-in for a flash region: a foreign static with interior
    /// mutability, as `claim_linker_region!` models it.
    struct Flash([UnsafeCell<MaybeUninit<u8>>; LEN]);

    // SAFETY: A Rust `static` must be `Sync`, unlike the foreign static it
    // stands in for. Only `claim_shared_permits_writes_through_cells` accesses
    // `FLASH`, from one thread.
    unsafe impl Sync for Flash {}

    static FLASH: Flash = Flash([const { UnsafeCell::new(MaybeUninit::new(0)) }; LEN]);

    /// Stand-in for a RAM region, as `claim_linker_region_mut!` models it.
    static mut RAM: [MaybeUninit<u8>; LEN] = [MaybeUninit::new(0); LEN];

    // Stand-ins for an architecture bounds macro. The `asm!` in a real bounds
    // macro is modeled as opaque code returning a pointer to the allocation
    // that the linker created for the symbol pair; here, that allocation is a
    // static. There is one macro per region, and each ignores the symbol names.

    macro_rules! flash_bounds {
        ($start_sym:literal, $end_sym:literal) => {{
            let start = (&raw const FLASH.0).cast_mut().cast::<u8>();
            (start, start.addr() + LEN)
        }};
    }

    macro_rules! ram_bounds {
        ($start_sym:literal, $end_sym:literal) => {{
            let start = (&raw mut RAM).cast::<u8>();
            (start, start.addr() + LEN)
        }};
    }

    macro_rules! null_bounds {
        ($start_sym:literal, $end_sym:literal) => {
            (core::ptr::null_mut::<u8>(), 0_usize)
        };
    }

    macro_rules! inverted_bounds {
        ($start_sym:literal, $end_sym:literal) => {{
            let start = (&raw const FLASH.0).cast_mut().cast::<u8>();
            (start, start.addr() - 1)
        }};
    }

    macro_rules! too_long_bounds {
        ($start_sym:literal, $end_sym:literal) => {{
            let start = (&raw const FLASH.0).cast_mut().cast::<u8>();
            (start, usize::MAX)
        }};
    }

    #[test]
    fn claim_shared_permits_writes_through_cells() {
        // SAFETY: Only this test claims `FLASH`, which is readable, and it is
        // accessed only through the returned cells.
        let cells =
            unsafe { super::claim_linker_region!("_sflash", "_eflash", flash_bounds) }.unwrap();
        assert_eq!(cells.len(), LEN);

        // Simulate a flash controller writing through a pointer derived from
        // the cells, as the model permits.
        let ptr = cells.as_ptr().cast_mut().cast::<u8>();
        // SAFETY: `ptr` is derived from the cells, and `3 < LEN`.
        unsafe { ptr.add(3).write_volatile(0xAA) };

        // SAFETY: Every byte of `FLASH` is initialized, and nothing writes the
        // cells while they are read.
        unsafe {
            assert_eq!(cells[3].get().read().assume_init(), 0xAA);
            assert_eq!(cells[2].get().read().assume_init(), 0);
        }
    }

    #[test]
    fn claim_mut_permits_rust_writes() {
        // SAFETY: Only this test claims `RAM`, which is readable and writable,
        // and it is accessed only through the returned slice.
        let ram = unsafe { super::claim_linker_region_mut!("_sram", "_eram", ram_bounds) }.unwrap();
        assert_eq!(ram.len(), LEN);

        ram[5] = MaybeUninit::new(0x55);
        // SAFETY: Every byte of `RAM` is initialized.
        unsafe {
            assert_eq!(ram[5].assume_init(), 0x55);
            assert_eq!(ram[4].assume_init(), 0);
        }
    }

    #[test]
    fn claim_rejects_invalid_regions() {
        // SAFETY: These regions are rejected before any slice is created.
        unsafe {
            assert!(super::claim_linker_region!("_snull", "_enull", null_bounds).is_none());
            assert!(super::claim_linker_region_mut!("_snull", "_enull", null_bounds).is_none());
            assert!(
                super::claim_linker_region!("_sinverted", "_einverted", inverted_bounds).is_none()
            );
            assert!(super::claim_linker_region!("_slong", "_elong", too_long_bounds).is_none());
        }
    }
}
