// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Cortex-M synchronization implementation for Rust when using DMA.

use kernel::platform::dma_fence::DmaFence;

/// An implementation of [`DmaFence`] for ARM Cortex-M systems.
///
/// The provided `release` and `acquire` methods use opaque assembly
/// blocks and the THUMB `DMB` instructions to make prior writes to
/// shared buffers visible to DMA devices, and DMA writes visible
/// subsequent memory reads, as specified in the ARM Cortex-M
/// Programming Guide to Memory Barrier Instructions [1].
///
/// [1]: https://developer.arm.com/documentation/dai0321/a/
#[derive(Debug, Copy, Clone)]
pub struct CortexMDmaFence {
    _private: (),
}

impl CortexMDmaFence {
    /// Construct a new [`CortexMDmaFence`].
    ///
    /// # Safety
    ///
    /// The caller must ensure that this instance (and any copies of it) is only
    /// used with DMA buffers that are not covered by an enabled data cache, as
    /// `CortexMDmaFence` performs no cache maintenance. This holds on Cortex-M
    /// cores without a data cache (e.g., Cortex-M0, M3, M4, M33), and on cores
    /// with one (e.g., Cortex-M7) only when the data cache is disabled or the
    /// buffers are in non-cacheable memory.
    pub unsafe fn new() -> Self {
        Self { _private: () }
    }
}

// SAFETY: This implementation upholds the guarantees of the [`DmaFence`]
// trait's safety section as follows:
//
// 1. **Release**: The `asm!` block in `release` does not set `nomem` and takes
//    a pointer derived from `slice_ptr` as an input, so the compiler must
//    assume the block reads all of `slice_ptr`. It therefore cannot sink
//    earlier writes to `slice_ptr` past the block. The `DMB` instruction then
//    ensures that, in hardware, all memory accesses before it are observed
//    before any memory access after it, including the MMIO access that starts
//    the DMA operation. This follows the ARM guidance for DMA in [AN321].
//
// 2. **Acquire**: Symmetrically, the `asm!` block in `acquire` does not set
//    `nomem`, so the compiler must assume it writes all of `slice_ptr`. It
//    therefore cannot hoist later reads of `slice_ptr` above the block, or
//    reuse values of `slice_ptr` it read before the block. The `DMB` ensures
//    that the MMIO or memory read that observed the DMA operation's completion
//    is ordered before any subsequent read of `slice_ptr`.
//
// 3. **Scope**: `DMB` orders memory accesses but performs no cache maintenance.
//    Guarantees 1 and 2 therefore hold only when `slice_ptr` is not covered by
//    an enabled data cache. This restriction is placed on callers of the
//    `unsafe` constructor [`CortexMDmaFence::new`].
//
// [AN321]: https://developer.arm.com/documentation/dai0321/a/
#[cfg(all(target_arch = "arm", target_os = "none"))]
unsafe impl DmaFence for CortexMDmaFence {
    fn release<T>(self, slice_ptr: *mut [T]) {
        let slice_start_ptr: *mut T = slice_ptr.cast();
        // SAFETY: This complies with the asm safety requirements:
        // - INPUTS: The register mapped to `dma_buffer_ptr_reg` holds the
        //   buffer's start pointer. The asm never dereferences it; it is passed
        //   so the compiler must treat the buffer as accessible to this block.
        // - OUTPUTS: This does not write any registers.
        // - Options set:
        // - Options not set:
        //   - nomem: Must not be set because the fence instruction with the
        //     input reg prevents re-ordering of buffer accesses across the
        //     call.
        //   - nostack: This does not use the stack anyway.
        //   - preserves_flags: This does not change flags anyway.
        //   - pure: Barrier instructions have side-effects.
        //   - readonly: Must not be set because of the memory fence.
        //   - noreturn: we do fall-through
        //   - att_syntax: not on arm
        //   - raw: not required
        unsafe {
            core::arch::asm!(
                "
    // This block is opaque to the compiler; the compiler must assume
    // that the block could read to the entire buffer from which the
    // pointer stored in {dma_buffer_ptr_reg} was derived.
    //
    // Do not reorder prior memory reads or writes over subsequent
    // I/O reads or writes.
    dmb
                ",
                dma_buffer_ptr_reg = in(reg) slice_start_ptr,
                options(nostack, preserves_flags),
            );
        }
    }

    fn acquire<T>(self, slice_ptr: *mut [T]) {
        let slice_start_ptr: *mut T = slice_ptr.cast();
        // SAFETY: This complies with the asm safety requirements:
        // - INPUTS: The register mapped to `dma_buffer_ptr_reg` holds the
        //   buffer's start pointer. The asm never dereferences it; it is passed
        //   so the compiler must treat the buffer as accessible to this block.
        // - OUTPUTS: This does not write any registers.
        // - Options set:
        // - Options not set:
        //   - nomem: Must not be set because the fence instruction with the
        //     input reg prevents re-ordering of buffer accesses across the
        //     call.
        //   - nostack: This does not use the stack anyway.
        //   - preserves_flags: This does not change flags anyway.
        //   - pure: Barrier instructions have side-effects.
        //   - readonly: Must not be set because of the memory fence.
        //   - noreturn: we do fall-through
        //   - att_syntax: not on arm
        //   - raw: not required
        unsafe {
            core::arch::asm!(
                "
    // This block is opaque to the compiler; the compiler must assume
    // that the block could write to the entire buffer from which the
    // pointer stored in {dma_buffer_ptr_reg} was derived.
    //
    // Do not reorder prior I/O reads or writes over subsequent
    // memory reads or writes.
    dmb
                ",
                dma_buffer_ptr_reg = in(reg) slice_start_ptr,
                options(nostack, preserves_flags),
            );
        }
    }
}

// SAFETY: Unused mock implementation.
#[cfg(not(all(target_arch = "arm", target_os = "none")))]
unsafe impl DmaFence for CortexMDmaFence {
    fn release<T>(self, _buf: *mut [T]) {
        // When building for another architecture, such as for tests or CI:
        unimplemented!("CortexMDmaFence can only be used on cortex-m targets");
    }

    fn acquire<T>(self, _buf: *mut [T]) {
        // When building for another architecture, such as for tests or CI:
        unimplemented!("CortexMDmaFence can only be used on cortex-m targets");
    }
}
