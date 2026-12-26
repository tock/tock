// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Leon Schuermann <leon@is.currently.online> 2026.
// Copyright Tock Contributors 2026.

//! DMA fence synchronization primitives for sharing memory with DMA
//! peripherals.

/// Synchronization primitives for safely sharing memory with DMA peripherals.
///
/// An implementation of _acquire_ and _release_ memory fence operations to
/// expose memory reads and writes by Rust and DMA peripherals to each other.
/// These operations are from the perspective of Rust and the Tock kernel: a
/// memory buffer is _released_ to the DMA peripheral, and then after the DMA
/// operation is fully completed, _acquired_ back from the DMA peripheral.
///
/// When starting a DMA operation over a buffer prepared from Rust, it is
/// important that the buffer's current contents are actually observable by the
/// DMA hardware. Similarly, when a DMA operation is finished, we must ensure
/// that Rust can see the latest buffer contents, as written by a DMA
/// peripheral. However, instruction reordering by both the compiler, hardware,
/// and non cache-coherent platforms complicate this story. These optimizations
/// can mean that a write from within Rust may not be visible to a DMA
/// peripheral, or a write performed by a DMA peripheral may not be visible to
/// Rust.
///
/// This trait provides [`acquire`](Self::acquire) and
/// [`release`](Self::release) memory fences that recover these guarantees for
/// DMA buffers in the presence of compiler reordering and, if present on the
/// target platform, hardware reordering or non-coherent caches.
///
/// Implementations may use any chip-specific DMA synchronization mechanism.
/// They do not need to order memory accesses between CPU cores; this trait
/// orders accesses only between the CPU core which manages the DMA transaction
/// and DMA peripherals.
///
/// These fences do not synchronize with DMA hardware on their own. Safety
/// guarantee 1 holds only together with an atomic store the program performs
/// after the fence, and guarantee 2 only together with the program's
/// observation that a DMA operation has completed.
/// Calling [`acquire`](Self::acquire) or [`release`](Self::release) without
/// these is not itself unsafe; the guarantees simply do not apply. Code that
/// relies on the guarantees for soundness must establish their conditions,
/// typically in the module that owns the peripheral's DMA control registers,
/// as part of invariants anchored by its `unsafe` constructor.
///
/// Tock drivers currently start DMA operations and observe their completion
/// using non-atomic volatile MMIO accesses (e.g., through `tock-registers`).
/// Under Rust's current semantics, these do not establish the happens-before
/// relationship that guarantees 1 and 2 require. This is a known gap until
/// volatile atomic operations are available. In practice, current toolchains
/// are not known to compile non-atomic volatile accesses used this way any
/// differently from atomic ones.
///
/// Certain platforms require platform-specific instructions to synchronize
/// memory with DMA: for instance, the RISC-V unprivileged spec (version
/// 20250508) states that "\[n\]on-coherent DMA may need additional
/// synchronization (such as cache flush or invalidate mechanisms); currently
/// any such extra synchronization will be device-specific" [1]. Therefore, Tock
/// uses a DMA-specific trait implemented by its target architecture and
/// platform crates.
///
/// [1]: https://docs.riscv.org/reference/isa/_attachments/riscv-unprivileged.pdf
///
/// # Safety
///
/// Code that shares memory with DMA peripherals relies on these fences for
/// soundness. An incorrect implementation can, for example, let DMA-issued
/// writes become visible to Rust only *after* a shared reference to the buffer
/// has been created, violating Rust's aliasing assumptions.
///
/// Implementations must guarantee the following for every `buf` passed to these
/// methods, accounting for reordering by the compiler, the CPU, and any
/// non-coherent caches:
///
/// 1. **Release:** If the program performs an atomic store that follows
///    `release(buf)` in program order (for example, an MMIO store performed
///    with inline assembly that starts a DMA operation, or a store that makes
///    `buf` available to an already-running DMA engine), and has given the
///    hardware `buf`'s provenance before or by that store, then every read of
///    `buf` performed before the call happens before, and every write to
///    `buf` performed before the call is visible to, every access to `buf`
///    the DMA hardware makes after observing that store.
///
/// 2. **Acquire:** If the program has observed that a DMA operation over
///    `buf` has completed, and `acquire(buf)` follows that observation in
///    program order, then every access to `buf` performed after
///    `acquire(buf)` returns happens after every access to `buf` by that DMA
///    operation: reads observe all of its writes, and writes are not
///    overwritten by it. The program may observe completion directly, through
///    an atomic load of a value the hardware produces on completion (for
///    example, an MMIO load performed with inline assembly), or indirectly,
///    through a chain of synchronizing operations (for example, an interrupt
///    handler that is delivered the completion interrupt and signals the
///    kernel's main loop).
///
/// 3. **Scope:** Guarantees 1 and 2 hold for every DMA operation that an
///    instance of the implementing type can be used with. An implementation may
///    restrict this set (for example, to cache-coherent memory only) only if
///    every way of constructing an instance guarantees that the instance will
///    only be used within that set (for example, if all constructors are
///    `unsafe` and pass this requirement to their callers).
pub unsafe trait DmaFence: core::fmt::Debug + Send + Sync + Copy {
    /// Order prior accesses to `buf` before subsequent accesses by DMA
    /// hardware.
    ///
    /// Call this after the last access to `buf` and before the atomic store
    /// that makes `buf` available to DMA hardware (for example, by starting a
    /// DMA operation over it).
    ///
    /// # Implementation Requirements
    ///
    /// Implementations must uphold guarantee 1 (**Release**) of the trait's
    /// `# Safety` section. This includes preventing the compiler and the CPU
    /// from reordering prior accesses to `buf` past a subsequent atomic store
    /// and, on platforms with non-coherent caches, writing back dirty cache
    /// lines covering `buf` before returning.
    fn release<T>(self, buf: *mut [T]);

    /// Order subsequent accesses to `buf` after a completed DMA operation.
    ///
    /// Call this after the program has observed that the DMA operation over
    /// `buf` has completed (see guarantee 2), and before accessing `buf` or
    /// creating a reference to it.
    ///
    /// # Implementation Requirements
    ///
    /// Implementations must uphold guarantee 2 (**Acquire**) of the trait's
    /// `# Safety` section. This includes preventing the compiler and the CPU
    /// from reordering subsequent accesses to `buf` before a prior atomic load
    /// and, on platforms with non-coherent caches, invalidating cache lines
    /// covering `buf` before returning.
    fn acquire<T>(self, buf: *mut [T]);
}
