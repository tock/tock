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
/// Calling [`acquire`](Self::acquire) or [`release`](Self::release) at the
/// wrong time is not itself unsafe, but safety guarantees 1 and 2 only hold
/// when they are called as described above. Code that relies on these
/// guarantees for soundness (e.g., before creating a reference into a buffer
/// previously written by DMA) is responsible for calling them in that order. In
/// particular, the (necessarily `unsafe`) operation that starts a DMA operation
/// must give the hardware an address derived from the same `buf` passed to
/// `release`, and Rust code must not access `buf` between `release(buf)` and
/// `acquire(buf)`.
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
/// has been created, violating Rust's aliasing assumptions.
///
/// Implementations must guarantee the following for every `buf` passed to these
/// methods, accounting for reordering by the compiler, the CPU, and any
/// non-coherent caches:
///
/// 1. **Release:** As far as the compiler is concerned, `release(buf)` behaves
///    like a call to opaque code that may read and write any part of `buf`
///    and may retain a pointer derived from `buf`. In addition, every read of
///    `buf` performed before the call completes before, and every write to
///    `buf` performed before the call is visible to, any DMA operation
///    initiated after `release(buf)` returns.
///
/// 2. **Acquire:** As far as the compiler is concerned, `acquire(buf)` behaves
///    like a call to opaque code that may read and write any part of `buf`,
///    including through a pointer retained by an earlier `release(buf)`. In
///    addition, if `acquire(buf)` is called after the program has observed
///    that a DMA operation over `buf` has completed, then every access to
///    `buf` performed after `acquire(buf)` returns is ordered after all
///    accesses to `buf` by that operation: reads observe all of its writes,
///    and writes are not overwritten by it.
///
/// 3. **Scope:** Guarantees 1 and 2 hold for every DMA operation that an
///    instance of the implementing type can be used with. An implementation may
///    restrict this set (for example, to cache-coherent memory only) only if
///    every way of constructing an instance guarantees that the instance will
///    only be used within that set (for example, if all constructors are
///    `unsafe` and pass this requirement to their callers).
pub unsafe trait DmaFence: core::fmt::Debug + Send + Sync + Copy {
    /// Hand `buf` off for a subsequent DMA operation.
    ///
    /// Call this after the last access to `buf` and before the operation that
    /// starts a DMA operation over `buf`.
    ///
    /// # Implementation Requirements
    ///
    /// Implementations must uphold guarantee 1 (**Release**) of the trait's
    /// `# Safety` section. In practice, this means passing a pointer derived
    /// from `buf` as an input to an `asm!` block that does not specify the
    /// `nomem`, `readonly`, or `pure` options; issuing a hardware barrier that
    /// orders prior loads and stores before subsequent I/O accesses; and, on
    /// platforms with non-coherent caches, writing back dirty cache lines
    /// covering `buf` before returning.
    fn release<T>(self, buf: *mut [T]);

    /// Take `buf` back after a completed DMA operation.
    ///
    /// Call this after observing that the DMA operation over `buf` has
    /// completed, and before accessing `buf` or creating a reference to it.
    /// Calling it earlier is not unsafe in itself, but guarantee 2 does not
    /// hold in that case.
    ///
    /// # Implementation Requirements
    ///
    /// Implementations must uphold guarantee 2 (**Acquire**) of the trait's
    /// `# Safety` section. In practice, this means passing a pointer derived
    /// from `buf` as an input to an `asm!` block that does not specify the
    /// `nomem`, `readonly`, or `pure` options; issuing a hardware barrier that
    /// orders the prior completion observation before subsequent loads and
    /// stores to `buf`; and, on platforms with non-coherent caches,
    /// invalidating cache lines covering `buf` before returning.
    fn acquire<T>(self, buf: *mut [T]);
}
