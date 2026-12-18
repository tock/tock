// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Ownership claims for ranges of flash.
//!
//! A board claims its application flash once, typically with
//! [`claim_linker_region!`](crate::utilities::helpers::claim_linker_region),
//! and creates a single [`ReadOnlyFlashClaim`] covering all of it. The kernel
//! splits that claim into disjoint ranges and moves each one to its owner:
//! first a process binary in the loader, then the live process created from it.
//! Below, the *claimed region* is all of the flash the board claimed, and a
//! *claim* is a [`FlashClaim`] for one range of it.
//!
//! A claim is the only way to access the flash memory it covers, and it is not
//! `Copy`. Every claim keeps a pointer to the root of the claimed region, and
//! derives its own pointers from that root, so claims can be split and merged
//! again without narrowing their provenance.
//!
//! A claim lends its bytes through [`FlashClaim::with_bytes`], only for the
//! duration of a closure, never as a returned reference, so its owner can
//! later move the claim elsewhere. Until the rest of the kernel borrows flash
//! through claims, a few `pub(crate)` escape hatches, marked
//! `TODO(strict-prov)`, break these rules.
//!
//! A `FlashClaim<M>` has one of three modes, exposed as aliases:
//!
//! - [`ReadOnlyFlashClaim`]: may only be borrowed.
//! - [`ProgrammableFlashClaim`]: may also be moved to a *writer*, meaning
//!   anything that modifies the flash through a pointer from the claim, such
//!   as a flash controller and its driver.
//! - [`WritingFlashClaim`]: held by a writer while a write is in progress. It
//!   is the only mode that gives out a pointer for writing, and the only one
//!   that cannot be borrowed.
//!
//! A write follows the same pattern as a DMA buffer
//! ([`DmaSliceMut`](crate::utilities::dma_slice::DmaSliceMut)). The writer
//! calls [`FlashClaim::start_write`], which issues a release fence and returns
//! a `WritingFlashClaim`. Once the write is complete, it calls the `unsafe`
//! [`FlashClaim::finish_write`], which issues an acquire fence and returns the
//! `ProgrammableFlashClaim`.
//!
//! Possession of a claim and its mode provide two separate guarantees:
//!
//! - Possession provides soundness: no Rust code can borrow memory while it is
//!   being written, because the writer holds the only claim for it, in a mode
//!   that cannot be borrowed.
//! - The mode provides authority: whether the owner may cause the flash to be
//!   rewritten at all. For example, a credential checker given a read-only
//!   claim can borrow the flash but cannot cause it to be rewritten. Any owner
//!   may give up this authority, with [`FlashClaim::into_read_only`], but only
//!   the kernel can grant it, by converting a read-only claim into a
//!   programmable one.

use core::cell::UnsafeCell;
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::ptr::NonNull;

use crate::platform::dma_fence::DmaFence;

/// The modes of a [`FlashClaim`]. The types are public, so they may appear in
/// the public aliases, but this module is private, so code outside the kernel
/// can name a mode only through those aliases.
mod mode {
    /// The mode of a claim whose owner may only borrow its range.
    pub enum ReadOnly {}

    /// The mode of a claim whose owner may also move it to a writer.
    pub enum Programmable {}

    /// The mode of a claim that a writer holds while a write is in progress.
    pub enum Writing {}

    /// The modes whose claims may be borrowed.
    pub trait Borrowable {}
    impl Borrowable for ReadOnly {}
    impl Borrowable for Programmable {}
}
use mode::{Borrowable, Programmable, ReadOnly, Writing};

/// A claim for a range of a claimed flash region, in mode `M`.
///
/// Claims own disjoint ranges and are not `Copy`. `M` is `ReadOnly`,
/// `Programmable`, or `Writing`.
pub struct FlashClaim<M> {
    // Every claim's range lies within the claimed region, and no two claims
    // own the same byte, except as `alias` allows. Every struct literal in
    // this module must uphold this; `with_bytes` relies on it.
    /// The start of the claimed region, with provenance for all of it.
    root: NonNull<UnsafeCell<u8>>,
    /// The offset of this claim's range from `root`.
    start: usize,
    /// The length of this claim's range in bytes.
    len: usize,
    _mode: PhantomData<M>,
}

/// A claim for a range of flash that its owner may only borrow.
pub type ReadOnlyFlashClaim = FlashClaim<ReadOnly>;

/// A claim for a range of flash that its owner may borrow, or move to a writer.
pub type ProgrammableFlashClaim = FlashClaim<Programmable>;

/// A claim for a range of flash that a writer is writing.
///
/// Dropping it leaks the range, which is safe even if a write is still in
/// progress.
pub type WritingFlashClaim = FlashClaim<Writing>;

impl<M> FlashClaim<M> {
    /// Return a pointer to the start of the claim's range.
    pub fn as_ptr(&self) -> *const u8 {
        // `start` is within the claimed region, so this stays in bounds.
        // `wrapping_add` avoids an `unsafe` `add`.
        self.root
            .as_ptr()
            .wrapping_add(self.start)
            .cast_const()
            .cast()
    }

    /// Return the length of the claim's range in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Return whether the claim's range is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Split the claim into `[0, mid)` and `[mid, len)` of its range.
    ///
    /// Returns the claim unchanged if `mid` is greater than its length.
    pub fn split_at(self, mid: usize) -> Result<(Self, Self), Self> {
        if mid > self.len {
            return Err(self);
        }
        // The two halves partition this claim's range, which is consumed.
        Ok((
            FlashClaim { len: mid, ..self },
            FlashClaim {
                start: self.start + mid,
                len: self.len - mid,
                ..self
            },
        ))
    }

    /// Merge the claim with `other`, which must start where this one ends.
    ///
    /// Returns both claims unchanged if they are not from the same claimed
    /// region, or are not adjacent.
    pub fn merge(self, other: Self) -> Result<Self, (Self, Self)> {
        // Once the roots match, both ranges lie within the same claimed
        // region, so this does not overflow. The merged range is exactly the
        // union of the two consumed claims' ranges.
        if self.root != other.root || self.start + self.len != other.start {
            return Err((self, other));
        }
        Ok(FlashClaim {
            len: self.len + other.len,
            ..self
        })
    }
}

impl<M: Borrowable> FlashClaim<M> {
    /// Lend the claim's range to `f`, as a shared slice.
    pub fn with_bytes<R>(&self, f: impl FnOnce(&[u8]) -> R) -> R {
        // SAFETY:
        // - The pointer is non-null (`root` is `NonNull`), aligned (`u8`), and
        //   derived from the root, so it has provenance for the claim's range,
        //   which lies within the claimed region.
        // - The claimed region is initialized (see `new`, and
        //   `from_static_slice`'s `&[u8]`).
        // - The range lies within the claimed region, which is itself a valid
        //   slice, so its length is at most `isize::MAX`.
        // - Nothing writes the range while the slice lives: this claim is the
        //   only one for it (or the caller of `alias` ensures nothing writes
        //   it), it is not a `WritingFlashClaim`, and the borrow of `self`
        //   keeps it from being converted into one.
        f(unsafe { core::slice::from_raw_parts(self.as_ptr(), self.len) })
    }
}

impl FlashClaim<ReadOnly> {
    /// Create a claim for all of a claimed region of flash.
    ///
    /// # Safety
    ///
    /// - Every byte of `cells` is initialized, for example because it was
    ///   erased or programmed before the kernel started.
    /// - This is the only claim created from `cells`, and nothing accesses
    ///   `cells` except through this claim and claims derived from it (split,
    ///   merged, or converted).
    pub unsafe fn new(cells: &'static [UnsafeCell<MaybeUninit<u8>>]) -> Self {
        Self {
            root: NonNull::from(cells).cast(),
            start: 0,
            len: cells.len(),
            _mode: PhantomData,
        }
    }

    /// Convert the claim into one that may be moved to a writer.
    ///
    /// This grants the authority to have the range rewritten, so only the
    /// kernel may call it: outside the kernel, a read-only claim stays
    /// read-only.
    ///
    /// TODO(strict-prov): [into-programmable] To be callable outside the
    /// kernel, this will need a capability.
    pub(crate) fn into_programmable(self) -> ProgrammableFlashClaim {
        FlashClaim {
            root: self.root,
            start: self.start,
            len: self.len,
            _mode: PhantomData,
        }
    }

    /// Borrow the claim's range for the rest of the program.
    ///
    /// TODO(strict-prov): [tbf-offsets] [cred-check-token] The TBF header, the
    /// footers, and the credential checker still hold `'static` borrows of
    /// flash. Remove this once they borrow through claims.
    ///
    /// # Safety
    ///
    /// Nothing may write any part of the range that is still borrowed through
    /// the returned slice, or through a slice of it.
    pub(crate) unsafe fn as_static_slice(&self) -> &'static [u8] {
        // SAFETY: The pointer is valid as in `with_bytes`, and the caller
        // ensures that nothing writes the memory while it is borrowed.
        unsafe { core::slice::from_raw_parts(self.as_ptr(), self.len) }
    }

    /// Create a second claim for the same range.
    ///
    /// TODO(strict-prov): [unused-flash] Dynamic process loading reads all of
    /// flash, and takes new process binaries out of it, through such a
    /// second claim. Remove this once the unused flash is held in a pool.
    ///
    /// # Safety
    ///
    /// Nothing may write any part of the range while it is borrowed through
    /// [`with_bytes`](FlashClaim::with_bytes) on this claim, the returned
    /// claim, or any claim derived from either.
    pub(crate) unsafe fn alias(&self) -> Self {
        FlashClaim { ..*self }
    }

    /// Create a claim for flash given as a shared slice.
    ///
    /// TODO(strict-prov): Remove once boards claim app flash and pass a claim
    /// to [`load_processes`](crate::process::load_processes).
    ///
    /// # Safety
    ///
    /// Nothing may write `bytes` through the returned claim or any claim
    /// derived from it, including through `into_programmable`. The claim's
    /// provenance comes from a shared `&[u8]`, not from cells, so any such
    /// write would be undefined behavior.
    pub(crate) unsafe fn from_static_slice(bytes: &'static [u8]) -> Self {
        Self {
            root: NonNull::from(bytes).cast(),
            start: 0,
            len: bytes.len(),
            _mode: PhantomData,
        }
    }
}

impl FlashClaim<Programmable> {
    /// Start a write to the claim's range.
    ///
    /// Call this immediately before starting the write. `fence` makes prior Rust
    /// writes to the range visible to the writer. The writer must access the
    /// range through [`as_mut_ptr`](FlashClaim::as_mut_ptr), which carries the
    /// provenance it needs.
    pub fn start_write(self, fence: impl DmaFence) -> WritingFlashClaim {
        fence.release::<u8>(core::ptr::slice_from_raw_parts_mut(
            self.as_ptr().cast_mut(),
            self.len,
        ));
        FlashClaim {
            root: self.root,
            start: self.start,
            len: self.len,
            _mode: PhantomData,
        }
    }

    /// Give up the right to move the claim to a writer.
    pub fn into_read_only(self) -> ReadOnlyFlashClaim {
        FlashClaim {
            root: self.root,
            start: self.start,
            len: self.len,
            _mode: PhantomData,
        }
    }
}

impl FlashClaim<Writing> {
    /// Return a pointer through which the writer may write the claim's range.
    ///
    /// The pointer is valid for writes until [`finish_write`](Self::finish_write).
    pub fn as_mut_ptr(&self) -> *mut u8 {
        // `start` is within the claimed region, so this stays in bounds.
        // `wrapping_add` avoids an `unsafe` `add`.
        self.root.as_ptr().wrapping_add(self.start).cast()
    }

    /// Finish a write: acquire the claim's range back from the writer.
    ///
    /// `fence` ensures that Rust observes everything the writer wrote, as for
    /// [`DmaSliceMut::take`](crate::utilities::dma_slice::DmaSliceMut::take).
    ///
    /// # Safety
    ///
    /// - The write is complete, as observed through an explicit memory or MMIO
    ///   read, and nothing, including the hardware, will write through a pointer
    ///   from [`as_mut_ptr`](Self::as_mut_ptr) again.
    /// - The fences passed here and to [`start_write`](FlashClaim::start_write)
    ///   are valid for this writer, as they would be for a DMA peripheral that
    ///   writes the range.
    pub unsafe fn finish_write(self, fence: impl DmaFence) -> ProgrammableFlashClaim {
        fence.acquire::<u8>(core::ptr::slice_from_raw_parts_mut(
            self.as_mut_ptr(),
            self.len,
        ));
        FlashClaim {
            root: self.root,
            start: self.start,
            len: self.len,
            _mode: PhantomData,
        }
    }
}

#[cfg(test)]
mod miri_tests {
    use super::*;
    use core::sync::atomic::{AtomicUsize, Ordering};

    const LEN: usize = 8;

    /// Stand-in for a claimed flash region, where byte `i` contains `i`.
    struct Flash([UnsafeCell<MaybeUninit<u8>>; LEN]);

    // SAFETY: A Rust `static` must be `Sync`, unlike the foreign static it
    // stands in for. Each `Flash` is accessed by one test, from one thread.
    unsafe impl Sync for Flash {}

    impl Flash {
        const fn new() -> Self {
            let mut cells = [const { UnsafeCell::new(MaybeUninit::new(0)) }; LEN];
            let mut i = 0;
            while i < LEN {
                cells[i] = UnsafeCell::new(MaybeUninit::new(i as u8));
                i += 1;
            }
            Flash(cells)
        }
    }

    /// Create a claim for a new region, separate from every other use of this
    /// macro.
    macro_rules! new_region {
        () => {{
            static FLASH: Flash = Flash::new();
            // SAFETY: Every byte is initialized, and `FLASH` is only
            // accessible here, so it is accessed only through this claim.
            unsafe { ReadOnlyFlashClaim::new(&FLASH.0) }
        }};
    }

    /// A fence that counts its calls, and checks that they are for `range`.
    #[derive(Debug, Clone, Copy)]
    struct TestFence<'a> {
        range: (usize, usize),
        releases: &'a AtomicUsize,
        acquires: &'a AtomicUsize,
    }

    // SAFETY: The simulated flash controller is ordinary code on the same
    // thread, using a pointer from the claim, so release and acquire hold
    // without any synchronization. `TestFence` is private to these tests, so it
    // is never used with real hardware.
    unsafe impl DmaFence for TestFence<'_> {
        fn release<T>(self, buf: *mut [T]) {
            assert_eq!((buf.cast::<T>().addr(), buf.len()), self.range);
            self.releases.fetch_add(1, Ordering::Relaxed);
        }

        fn acquire<T>(self, buf: *mut [T]) {
            assert_eq!((buf.cast::<T>().addr(), buf.len()), self.range);
            self.acquires.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Write `value` to byte `offset` of the claim's range, as a flash
    /// controller would, and check that both fences are issued.
    fn write(claim: ProgrammableFlashClaim, offset: usize, value: u8) -> ProgrammableFlashClaim {
        let (releases, acquires) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let fence = TestFence {
            range: (claim.as_ptr().addr(), claim.len()),
            releases: &releases,
            acquires: &acquires,
        };

        let writing = claim.start_write(fence);
        assert_eq!(releases.load(Ordering::Relaxed), 1);
        assert_eq!(acquires.load(Ordering::Relaxed), 0);

        assert!(offset < writing.len());
        // SAFETY: `offset` is within the range, which only `writing` covers,
        // or which is not borrowed if the claim was aliased.
        unsafe { writing.as_mut_ptr().add(offset).write_volatile(value) };

        // SAFETY: The write above is complete, and its pointer is gone. Both
        // fences are valid for this simulated controller (see `TestFence`).
        let claim = unsafe { writing.finish_write(fence) };
        assert_eq!(releases.load(Ordering::Relaxed), 1);
        assert_eq!(acquires.load(Ordering::Relaxed), 1);
        claim
    }

    #[test]
    fn split_partitions_range() {
        let (left, right) = new_region!().split_at(3).ok().unwrap();
        left.with_bytes(|l| {
            right.with_bytes(|r| {
                assert_eq!(l, [0, 1, 2]);
                assert_eq!(r, [3, 4, 5, 6, 7]);
            })
        });

        // Splitting at the end leaves an empty claim.
        let (right, empty) = right.split_at(5).ok().unwrap();
        assert_eq!(right.len(), 5);
        assert!(empty.is_empty());
        empty.with_bytes(|bytes| assert_eq!(bytes, [0_u8; 0]));

        // Splitting past the end returns the claim unchanged.
        let right = right.split_at(6).err().unwrap();
        right.with_bytes(|bytes| assert_eq!(bytes, [3, 4, 5, 6, 7]));
    }

    #[test]
    fn split_keeps_provenance_for_region() {
        // `ProcessStandard` derives pointers into the whole process binary
        // from the claim for its header.
        let (header, _app) = new_region!().split_at(3).ok().unwrap();
        // SAFETY: Byte 5 is within the region, is initialized, and is not
        // being written.
        assert_eq!(unsafe { header.as_ptr().add(5).read() }, 5);
    }

    #[test]
    fn merge_joins_adjacent_ranges() {
        let (a, rest) = new_region!().split_at(2).ok().unwrap();
        let (b, c) = rest.split_at(3).ok().unwrap();

        // Not adjacent, then adjacent but in the wrong order.
        let (a, c) = a.merge(c).err().unwrap();
        let (b, a) = b.merge(a).err().unwrap();

        let all = a.merge(b).ok().unwrap().merge(c).ok().unwrap();
        all.with_bytes(|bytes| assert_eq!(bytes, [0, 1, 2, 3, 4, 5, 6, 7]));
    }

    #[test]
    fn merge_rejects_other_region() {
        // These ranges have matching offsets, but in different regions.
        let (left, _) = new_region!().split_at(3).ok().unwrap();
        let (_, right) = new_region!().split_at(3).ok().unwrap();
        assert!(left.merge(right).is_err());
    }

    #[test]
    fn write_leaves_other_claims_borrowable() {
        let (header, app) = new_region!().split_at(3).ok().unwrap();

        // Write one range while the other is borrowed.
        let app = header.with_bytes(|bytes| {
            let app = write(app.into_programmable(), 1, 0xAA);
            assert_eq!(bytes, [0, 1, 2]);
            app
        });
        app.with_bytes(|bytes| assert_eq!(bytes, [3, 0xAA, 5, 6, 7]));

        let all = header.merge(app.into_read_only()).ok().unwrap();
        all.with_bytes(|bytes| assert_eq!(bytes, [0, 1, 2, 3, 0xAA, 5, 6, 7]));
    }

    #[test]
    fn alias_permits_writes_between_borrows() {
        let claim = new_region!();
        // SAFETY: The write below happens while neither claim is borrowed.
        let alias = unsafe { claim.alias() };

        alias.with_bytes(|bytes| assert_eq!(bytes[4], 4));
        write(claim.into_programmable(), 4, 0xAA);
        alias.with_bytes(|bytes| assert_eq!(bytes[4], 0xAA));
    }

    #[test]
    fn static_slice_permits_writes_outside_kept_borrow() {
        let claim = new_region!();
        // SAFETY: Only the first three bytes stay borrowed, and the write
        // below is outside them.
        let header = unsafe { &claim.as_static_slice()[..3] };

        write(claim.into_programmable(), 4, 0xAA);
        assert_eq!(header, [0, 1, 2]);
    }
}
