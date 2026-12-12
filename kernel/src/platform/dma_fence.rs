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
/// Ordinarily, we'd use the built-in [`core::sync::atomic::fence`] for this,
/// but that explicitly cannot be used to establish synchronization among
/// non-atomic accesses. Additionally, certain platforms require
/// platform-specific instructions to synchronize memory: for instance, the
/// RISC-V unprivileged spec (version 20250508) states that "\[n\]on-coherent
/// DMA may need additional synchronization (such as cache flush or invalidate
/// mechanisms); currently any such extra synchronization will be
/// device-specific" [1]. Therefore, Tock uses a DMA-specific trait implemented
/// by its target architecture and platform crates.
///
/// [1]: https://docs.riscv.org/reference/isa/_attachments/riscv-unprivileged.pdf
///
/// # Safety
///
/// Code that shares memory with DMA peripherals relies on these fences for
/// soundness. An incorrect implementation can, for example, let DMA-issued
/// writes become visible to Rust only *after* a shared reference to the buffer
/// has been created, violating Rust's aliasing assumptions, or let a DMA
/// peripheral read stale buffer contents.
///
/// Implementations must guarantee the following for every `buf` passed to these
/// methods, accounting for reordering by the compiler, the CPU, and any
/// non-coherent caches:
///
/// 1. **Release:** All writes to `buf` performed before `release(buf)` is
///    called are made visible to any DMA operation initiated by an MMIO access
///    issued after `release(buf)` returns.
///
/// 2. **Acquire:** If `acquire(buf)` is called after the program has observed,
///    through an MMIO or memory read, that a DMA operation has completed, then
///    every read of `buf` performed after `acquire(buf)` returns observes all
///    writes made to `buf` by that operation, and never an older value.
///
/// 3. **Scope:** Guarantees 1 and 2 hold for every DMA operation that an
///    instance of the implementing type can be used with. An implementation may
///    restrict this set (for example, to cache-coherent memory only) only if
///    every way of constructing an instance guarantees that the instance will
///    only be used within that set (for example, if all constructors are
///    `unsafe` and pass this requirement to their callers).
///
/// Implementations may use any chip-specific DMA synchronization mechanism.
/// They do not need to order memory accesses between CPU cores; this trait
/// orders accesses only between the CPU and DMA peripherals.
///
/// Calling [`acquire`](Self::acquire) or [`release`](Self::release) at the
/// wrong time is not itself unsafe, but guarantees 1 and 2 only hold when they
/// are called as described above. Code that relies on these guarantees for
/// soundness (e.g., before creating a reference into a buffer previously
/// written by DMA) is responsible for calling them in that order.
pub unsafe trait DmaFence: core::fmt::Debug + Send + Sync + Copy {
    /// Expose prior writes to `buf` to subsequent DMA operations.
    ///
    /// Call this after the last write to `buf` and before the MMIO access that
    /// starts a DMA operation over `buf`.
    ///
    /// # Implementation Requirements
    ///
    /// Implementations must uphold guarantee 1 (**Release**) of the trait's
    /// `# Safety` section: all writes to `buf` performed before this call are
    /// made visible to any DMA operation initiated by an MMIO access issued
    /// after this call returns. Among other things, this means the compiler
    /// must not sink prior writes to `buf` past this call and, on platforms
    /// with non-coherent caches, dirty cache lines covering `buf` must be
    /// written back to memory before this call returns.
    fn release<T>(self, buf: *mut [T]);

    /// Expose writes to `buf` by a completed DMA operation to subsequent
    /// reads.
    ///
    /// Call this after observing, through an MMIO or memory read, that the DMA
    /// operation over `buf` has completed, and before reading `buf` or creating
    /// a reference to it. Calling it earlier is not unsafe in itself, but the
    /// guarantee below does not hold in that case.
    ///
    /// # Implementation Requirements
    ///
    /// Implementations must uphold guarantee 2 (**Acquire**) of the trait's
    /// `# Safety` section: when called after the DMA operation's completion has
    /// been observed, every read of `buf` performed after this call returns
    /// observes all writes made to `buf` by that operation, and never an older
    /// value. Among other things, this means the compiler must not hoist later
    /// reads of `buf` above this call and, on platforms with non-coherent
    /// caches, any cache lines covering `buf` must be invalidated before this
    /// call returns.
    fn acquire<T>(self, buf: *mut [T]);
}
