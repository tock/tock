// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Leon Schuermann <leon@is.currently.online> 2026.
// Copyright Tock Contributors 2026.

use kernel::platform::dma_fence::DmaFence;

/// An implementation of [`DmaFence`] for RISC-V systems with cache-coherent DMA
/// memory accesses.
///
/// The provided `release` and `acquire` methods use opaque assembly blocks and
/// RISC-V `FENCE` instructions to make prior writes to DMA buffers visible to
/// DMA devices, and DMA writes visible to prior memory reads, respectively.
///
/// These primitives are sufficient to implement the `release` / `acquire`
/// semantics of [`DmaFence`] for cache-coherent platforms where all memory
/// writes written back are immediately visible to DMA devices, and all DMA
/// writes are immediately visible to CPU fetches.
///
/// For platforms where explicit cache-flush instructions are required, this
/// implementation alone is insufficient and must be extended with the necessary
/// platform-specific instructions.
#[derive(Debug, Copy, Clone)]
pub struct RiscvCoherentDmaFence {
    _private: (),
}

impl RiscvCoherentDmaFence {
    /// Construct a new [`RiscvCoherentDmaFence`].
    ///
    /// Refer to the [type-level documentation](Self) and the documentation of
    /// the [`DmaFence` trait](DmaFence) and [its implementation for
    /// `RiscvCoherentDmaFence`](<RiscvCoherentDmaFence as DmaFence>) for more
    /// details.
    ///
    /// # Safety
    ///
    /// This [`RiscvCoherentDmaFence`] implementation is insufficient for
    /// platforms with non-coherent DMA, where explicit cache-flush instructions
    /// are required. By using `unsafe`, callers of this function promise that
    /// the resulting instance is not used for non-coherent DMA mappings.
    pub unsafe fn new() -> Self {
        RiscvCoherentDmaFence { _private: () }
    }
}

#[cfg(riscv)]
unsafe impl DmaFence for RiscvCoherentDmaFence {
    /// Expose prior accesses to in-memory buffers to subsequent DMA operations.
    ///
    /// This assembly block ensures that neither the compiler, nor the CPU
    /// reorder any memory reads or writes beyond the point at which a
    /// subsequent memory or I/O access is made (e.g., to start a DMA
    /// transaction).
    ///
    /// Conventionally, we'd use the built-in `core::sync::atomic::fence` for
    /// this, but that explicitly cannot be used to establish synchronization
    /// among non-atomic accesses.
    ///
    /// Instead, to deal with any potential compiler re-ordering, we use an
    /// `asm!()` that does **not** have the `nomem` clobber set. This block is
    /// opaque to the compiler. We further explicitly pass in a pointer
    /// originating from, and thus carrying provenance of our DMA buffer. This
    /// should be sufficient to make the compiler assume that this function may
    /// read and write the entire DMA buffer, and thus cause it to commit all
    /// pending reads and writes before this `asm!()` block.
    ///
    /// To deal with any hardware re-ordering, we manually issue a RISC-V fence
    /// instruction with a predecessor set including all memory reads and writes
    /// (to make the buffer contents visible to hardware, and to ensure prior
    /// reads of the buffer complete before hardware may overwrite it), and a
    /// successor set of all memory reads and memory writes, and I/O reads or
    /// writes. Then, all updates to the buffer are guaranteed to be written out
    /// to memory, and all reads of the buffer are guaranteed to have completed,
    /// before starting a DMA operation by reading or writing an MMIO register.
    /// We include memory reads or writes in the successor set too, in case the
    /// memory containing the MMIO registers is incorrectly not mapped as I/O
    /// memory.
    ///
    /// This is only sufficient for platforms or devices with coherent DMA. As
    /// per the RISC-V unprivileged spec (version 20250508), "\[n\]on-coherent
    /// DMA may need additional synchronization (such as cache flush or
    /// invalidate mechanisms); currently any such extra synchronization will be
    /// device-specific" [1].
    ///
    /// [1]: https://docs.riscv.org/reference/isa/_attachments/riscv-unprivileged.pdf
    #[inline(always)]
    fn release<T>(self, slice_ptr: *mut [T]) {
        let slice_start_ptr: *mut T = slice_ptr.cast();
        unsafe {
            core::arch::asm!(
                "
    // This block is opaque to the compiler; it must assume
    // that it could read or write the entire buffer from which
    // the pointer stored in {dma_buffer_ptr_reg} was derived.

    // Do not reorder prior memory reads or writes over
    // subsequent I/O or memory reads or writes; see above Rust
    // source comment for explanation.
    fence rw, iorw
                ",
                dma_buffer_ptr_reg = in(reg) slice_start_ptr,
            );
        }
    }

    /// Expose prior writes by DMA peripherals to subsequent memory accesses.
    ///
    /// This assembly block ensures that neither the compiler, nor the CPU
    /// reorder any memory reads or writes before the point at which a prior
    /// memory or I/O read observed that a DMA operation has completed.
    ///
    /// Conventionally, we'd use the built-in `core::sync::atomic::fence` for
    /// this, but that explicitly cannot be used to establish synchronization
    /// among non-atomic accesses.
    ///
    /// Instead, to deal with any potential compiler re-ordering, we use an
    /// `asm!()` that does **not** have the `nomem` clobber set. This block
    /// is opaque to the compiler. We further explicitly pass in a pointer
    /// originating from, and thus carrying provenance of our DMA
    /// buffer. This should be sufficient to make the compiler assume that
    /// this function may read and write the entire DMA buffer, and thus
    /// prevent it from moving reads or writes to before this `asm!()` block.
    ///
    /// To deal with any hardware re-ordering, we manually issue a RISC-V
    /// fence instruction with a predecessor set including all memory reads
    /// and I/O reads (to ensure that the DMA buffer is only accessed _after_ a
    /// prior status register or in-memory descriptor indicates that the DMA
    /// operation has completed), and a successor set of all memory reads and
    /// writes. This prevents the CPU from reading the DMA buffer _before_ a
    /// prior read confirmed that the data was ready, and from making writes to
    /// the DMA buffer visible _before_ that read, where they could still be
    /// overwritten by the DMA operation.
    ///
    /// This is only sufficient for platforms or devices with coherent DMA. As
    /// per the RISC-V unprivileged spec (version 20250508), "\[n\]on-coherent
    /// DMA may need additional synchronization (such as cache flush or
    /// invalidate mechanisms); currently any such extra synchronization will be
    /// device-specific" [1].
    ///
    /// [1]: https://docs.riscv.org/reference/isa/_attachments/riscv-unprivileged.pdf
    #[inline(always)]
    fn acquire<T>(self, slice_ptr: *mut [T]) {
        let slice_start_ptr: *mut T = slice_ptr.cast();
        unsafe {
            core::arch::asm!(
                "
    // This block is opaque to the compiler; it must assume
    // that it could read or write the entire buffer from which
    // the pointer stored in {dma_buffer_ptr_reg} was derived.

    // Do not reorder subsequent memory reads or writes over
    // prior I/O or memory reads; see above Rust source comment
    // for explanation.
    fence ir, rw
                ",
                dma_buffer_ptr_reg = in(reg) slice_start_ptr,
            );
        }
    }
}

#[cfg(not(riscv_bare_metal))]
unsafe impl DmaFence for RiscvCoherentDmaFence {
    fn release<T>(self, _slice_ptr: *mut [T]) {
        // When building for another architecture, such as for tests or CI:
        unimplemented!("RiscvCoherentDmaFence can only be used on RISC-V targets");
    }
    fn acquire<T>(self, _slice_ptr: *mut [T]) {
        // When building for another architecture, such as for tests or CI:
        unimplemented!("RiscvCoherentDmaFence can only be used on RISC-V targets");
    }
}
