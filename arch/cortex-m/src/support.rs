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
macro_rules! __linker_symbol_ptr {
    ($linker_sym:literal) => {{
        // The below assembly loads the symbol address of `$linker_sym` into
        // `address`.
        let address: *mut u8;

        // SAFETY: this assembly is guaranteed to run only on Cortex-M
        // targets, loads one constant into one output register, and has no
        // other side effects. It cannot fault at runtime; at worst it results
        // in a link-time error if the specified symbols cannot be resolved.
        unsafe {
            ::core::arch::asm!(
                ::core::concat!("ldr {address_reg}, =", $linker_sym),
                address_reg = out(reg) address,
                options(pure, readonly, nostack, preserves_flags),
            );
        }

       ::core::option::Option::Some(address)
    }}
}

// On not cortex-m just don't do anything.
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
#[macro_export]
#[doc(hidden)]
macro_rules! __linker_symbol_ptr {
    ($linker_sym:literal) => {{ ::core::option::Option::None::<*mut ::core::primitive::u8> }};
}

/// Retrieve a `Option<*mut u8>` from a linker symbol.
///
/// The macro internally uses assembly to load the integer addresses of
/// both symbols *without* creating any intermediate dereferenceable Rust
/// objects over any parts of the memory region.
pub use crate::__linker_symbol_ptr as linker_symbol_ptr;
