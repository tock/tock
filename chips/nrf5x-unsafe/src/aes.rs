// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! AES128 driver, nRF5X-family, unsafe code

use kernel::utilities::StaticRef;
use kernel::utilities::cells::MapCell;
use kernel::utilities::dma_slice::DmaSliceMut;
use tock_registers_v0::interfaces::{Readable, Writeable};
use tock_registers_v0::registers::{ReadWrite, WriteOnly};
use tock_registers_v0::{register_bitfields, register_structs};

register_structs! {
    pub AesEcbRegisters {
        /// Start ECB block encrypt
        /// - Address 0x000 - 0x004
        (0x000 => task_startecb: WriteOnly<u32, Task::Register>),
        /// Abort a possible executing ECB operation
        /// - Address: 0x004 - 0x008
        (0x004 => task_stopecb: WriteOnly<u32, Task::Register>),
        /// Reserved
        (0x008 => _reserved1),
        /// ECB block encrypt complete
        /// - Address: 0x100 - 0x104
        (0x100 => event_endecb: ReadWrite<u32, Event::Register>),
        /// ECB block encrypt aborted because of a STOPECB task or due to an error
        /// - Address: 0x104 - 0x108
        (0x104 => event_errorecb: ReadWrite<u32, Event::Register>),
        /// Reserved
        (0x108 => _reserved2),
        /// Enable interrupt
        /// - Address: 0x304 - 0x308
        (0x304 => pub intenset: ReadWrite<u32, Intenset::Register>),
        /// Disable interrupt
        /// - Address: 0x308 - 0x30c
        (0x308 => pub intenclr: ReadWrite<u32, Intenclr::Register>),
        /// Reserved
        (0x30C => _reserved3),
        /// ECB block encrypt memory pointers
        /// - Address: 0x504 - 0x508
        (0x504 => ecbdataptr: ReadWrite<u32, EcbDataPointer::Register>),
        (0x508 => @END),
    }
}

register_bitfields! [u32,
    /// Start task
    pub Task [
        ENABLE OFFSET(0) NUMBITS(1)
    ],

    /// Read event
    pub Event [
        READY OFFSET(0) NUMBITS(1)
    ],

    /// Enabled interrupt
    pub Intenset [
        ENDECB OFFSET(0) NUMBITS(1),
        ERRORECB OFFSET(1) NUMBITS(1)
    ],

    /// Disable interrupt
    pub Intenclr [
        ENDECB OFFSET(0) NUMBITS(1),
        ERRORECB OFFSET(1) NUMBITS(1)
    ],

    /// ECB block encrypt memory pointers
    EcbDataPointer [
        POINTER OFFSET(0) NUMBITS(32)
    ]
];

/// Wrapper for managing MMIO for the AES ECB peripheral.
pub struct AesEcbRegistersManager {
    /// MMIO registers for the AES ECB peripheral.
    pub registers: StaticRef<AesEcbRegisters>,
    /// Holding place for the DMA buffer while DMA is in progress.
    dma_buf: MapCell<DmaSliceMut<'static, u8>>,
}

impl AesEcbRegistersManager {
    /// Create a new AES registers manager.
    ///
    /// # Safety
    ///
    /// This controls DMA hardware. As such, it must be unique, and the
    /// fence it uses must be appropriate for the chip. This requires:
    ///
    /// - This constructor must be called at most once.
    /// - There must not be any other code that accesses the ECB task, event,
    ///   or DMA pointer registers.
    /// - The chip must meet the requirements of
    ///   [`CortexMDmaFence::new`](cortexm::dma_fence::CortexMDmaFence::new)
    ///   for the memory the ECB peripheral accesses through DMA.
    pub unsafe fn new(regs: StaticRef<AesEcbRegisters>) -> Self {
        Self {
            registers: regs,
            dma_buf: MapCell::empty(),
        }
    }

    /// Start an ECB encryption with DMA.
    ///
    /// The buffer must cover the full 48-byte ECB data block:
    /// bytes 0–15 = key, bytes 16–31 = plaintext/counter, bytes 32–47 = ciphertext output.
    ///
    /// # Return
    ///
    /// `Ok(())` on successfully starting the DMA operation. `Err(())` if DMA
    /// is already busy.
    pub fn start_ecb_dma(&self, buf: &'static mut [u8]) -> Result<(), ()> {
        if self.dma_pending() {
            return Err(());
        }

        // SAFETY: The caller of `new` guaranteed that this chip meets the
        // requirements of `CortexMDmaFence::new` for the memory the ECB
        // peripheral accesses through DMA (see the Safety section of `new`).
        let fence = unsafe { cortexm::dma_fence::CortexMDmaFence::new() };

        // Create DmaSubSliceMut for the ECB data buffer. This ensures that we
        // can soundly share it with the DMA hardware.
        let ecb_dma_slice = DmaSliceMut::new_static(buf, fence);

        // Provide the buffer pointer to the ECB hardware. The hardware expects
        // the pointer to point at byte 0 of the 48-byte data block (the key).
        // The SubSliceMut covers the full ecb_data buffer (never sliced), so
        // as_mut_ptr() correctly points to byte 0.
        self.registers
            .ecbdataptr
            .write(EcbDataPointer::POINTER.val(ecb_dma_slice.as_mut_ptr() as u32));

        // Save the DmaSubSliceMut while the DMA operation executes.
        self.dma_buf.replace(ecb_dma_slice);

        // Clear the end and error events and start the ECB task. Clearing
        // both events here ensures that `finish_ecb_dma` only observes events
        // raised by this operation.
        self.registers.event_endecb.write(Event::READY::CLEAR);
        self.registers.event_errorecb.write(Event::READY::CLEAR);
        self.registers.task_startecb.write(Task::ENABLE::SET);

        Ok(())
    }

    /// Whether the ECB operation started by `start_ecb_dma` has completed.
    pub fn ecb_ended(&self) -> bool {
        self.registers.event_endecb.is_set(Event::READY)
    }

    /// Recover the DMA buffer, stopping any ECB operation still in progress.
    ///
    /// If the ECB operation started by [`start_ecb_dma`](Self::start_ecb_dma)
    /// has not completed, this triggers the STOPECB task and busy-waits until
    /// the hardware reports that the operation has either completed (ENDECB)
    /// or been aborted (ERRORECB). Every started ECB operation ends in one of
    /// these two events (it completes, is rejected, or is aborted by STOPECB or
    /// by an AES core conflict), so this wait terminates.
    ///
    /// Returns `None` if no DMA operation is pending.
    pub fn finish_ecb_dma(&self) -> Option<&'static mut [u8]> {
        let dma_slice = self.dma_buf.take()?;

        if !self.ecb_ended() {
            self.registers.task_stopecb.write(Task::ENABLE::SET);
            while !self.registers.event_endecb.is_set(Event::READY)
                && !self.registers.event_errorecb.is_set(Event::READY)
            {}
        }

        self.registers.event_endecb.write(Event::READY::CLEAR);
        self.registers.event_errorecb.write(Event::READY::CLEAR);

        // SAFETY: The caller of `new` guaranteed that this chip meets the
        // requirements of `CortexMDmaFence::new` for the memory the ECB
        // peripheral accesses through DMA (see the Safety section of `new`).
        let fence = unsafe { cortexm::dma_fence::CortexMDmaFence::new() };

        // SAFETY: `take` requires that the DMA operation over this buffer has
        // completed and that the hardware no longer accesses it.
        // - ECB DMA operations over this buffer are only started by
        //   `start_ecb_dma`, which is the only code that writes the DMA pointer
        //   and start task registers (see the Safety section of `new`).
        // - `start_ecb_dma` cleared both ENDECB and ERRORECB before starting
        //   the operation, and no other code writes these registers, so the
        //   ENDECB or ERRORECB event observed above was raised by that
        //   operation. After either event, the ECB peripheral no longer
        //   accesses the buffer: "The EasyDMA will have finished accessing the
        //   Data RAM when the ENDECB or ERRORECB is generated" (nRF52 Product
        //   Specification, ECB).
        // - That observation precedes the acquire fence in `take` in program
        //   order, as required by guarantee 2 (**Acquire**) of `DmaFence`. The
        //   event loads are non-atomic volatile accesses; see the known gap
        //   documented on `DmaFence`.
        Some(unsafe { dma_slice.take(fence) })
    }

    pub fn dma_pending(&self) -> bool {
        self.dma_buf.is_some()
    }
}
