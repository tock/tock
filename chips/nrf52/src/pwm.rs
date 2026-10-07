// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! PWM driver for nRF52.

use kernel::ErrorCode;
use kernel::hil;
use kernel::utilities::StaticRef;
use kernel::utilities::cells::OptionalCell;
use kernel::utilities::dma_slice::DmaSubSliceMutImmut;
use kernel::utilities::leasable_buffer::SubSliceMutImmut;
use tock_registers_v0::interfaces::Writeable;
use tock_registers_v0::registers::{ReadWrite, WriteOnly};
use tock_registers_v0::{register_bitfields, register_structs};

register_structs! {
    pub PwmRegisters {
        (0x000 => _reserved0),
        /// Stops PWM pulse generation on all channels at the end of current PWM period
        (0x004 => tasks_stop: WriteOnly<u32, TASK::Register>),
        /// Loads the first PWM value on all enabled channels
        (0x008 => tasks_seqstart: [WriteOnly<u32, TASK::Register>; 2]),
        /// Steps by one value in the current sequence on all enabled channels if DECODER.MO
        (0x010 => tasks_nextstep: WriteOnly<u32, TASK::Register>),
        (0x014 => _reserved1),
        /// Response to STOP task, emitted when PWM pulses are no longer generated
        (0x104 => events_stopped: ReadWrite<u32, EVENT::Register>),
        /// First PWM period started on sequence 0
        (0x108 => events_seqstarted: [ReadWrite<u32, EVENT::Register>; 2]),
        /// Emitted at end of every sequence 0, when last value from RAM has been
        /// applied to the wave counter
        (0x110 => events_seqend: [ReadWrite<u32, EVENT::Register>; 2]),
        /// Emitted at the end of each PWM period
        (0x118 => events_pwmperiodend: ReadWrite<u32, EVENT::Register>),
        /// Concatenated sequences have been played the amount of times defined in LOOP.CNT
        (0x11C => events_loopsdone: ReadWrite<u32, EVENT::Register>),
        (0x120 => _reserved2),
        /// Shortcut register
        (0x200 => shorts: ReadWrite<u32, SHORTS::Register>),
        (0x204 => _reserved3),
        /// Enable or disable interrupt
        (0x300 => inten: ReadWrite<u32, INTEN::Register>),
        /// Enable interrupt
        (0x304 => intenset: ReadWrite<u32, INTEN::Register>),
        /// Disable interrupt
        (0x308 => intenclr: ReadWrite<u32, INTEN::Register>),
        (0x30C => _reserved4),
        /// PWM module enable register
        (0x500 => enable: ReadWrite<u32, ENABLE::Register>),
        /// Selects operating mode of the wave counter
        (0x504 => mode: ReadWrite<u32, MODE::Register>),
        /// Value up to which the pulse generator counter counts
        (0x508 => countertop: ReadWrite<u32, COUNTERTOP::Register>),
        /// Configuration for PWM_CLK
        (0x50C => prescaler: ReadWrite<u32, PRESCALER::Register>),
        /// Configuration of the decoder
        (0x510 => decoder: ReadWrite<u32, DECODER::Register>),
        /// Amount of playback of a loop
        (0x514 => loopreg: ReadWrite<u32, LOOP::Register>),
        (0x518 => _reserved5),
        (0x520 => seq0: PwmSeqRegisters),
        (0x530 => _reserved6),
        (0x540 => seq1: PwmSeqRegisters),
        (0x550 => _reserved7),
        (0x560 => psel_out: [ReadWrite<u32>; 4]),
        (0x570 => @END),
    }
}

register_structs! {
    PwmSeqRegisters {
        (0x0 => seq_ptr: ReadWrite<u32>),
        (0x4 => seq_cnt: ReadWrite<u32, SEQ_CNT::Register>),
        (0x8 => seq_refresh: ReadWrite<u32, SEQ_REFRESH::Register>),
        (0xC => seq_enddelay: ReadWrite<u32, SEQ_ENDDELAY::Register>),
        (0x10 => @END),
    }
}

register_bitfields![u32,
    SHORTS [
        /// Shortcut between EVENTS_SEQEND[0] event and TASKS_STOP task
        SEQEND0_STOP 0,
        /// Shortcut between EVENTS_SEQEND[1] event and TASKS_STOP task
        SEQEND1_STOP 1,
        /// Shortcut between EVENTS_LOOPSDONE event and TASKS_SEQSTART[0] task
        LOOPSDONE_SEQSTART0 2,
        /// Shortcut between EVENTS_LOOPSDONE event and TASKS_SEQSTART[1] task
        LOOPSDONE_SEQSTART1 3,
        /// Shortcut between EVENTS_LOOPSDONE event and TASKS_STOP task
        LOOPSDONE_STOP 4
    ],
    INTEN [
        /// Enable or disable interrupt on EVENTS_STOPPED event
        STOPPED 1,
        /// Enable or disable interrupt on EVENTS_SEQSTARTED[0] event
        SEQSTARTED0 2,
        /// Enable or disable interrupt on EVENTS_SEQSTARTED[1] event
        SEQSTARTED1 3,
        /// Enable or disable interrupt on EVENTS_SEQEND[0] event
        SEQEND0 4,
        /// Enable or disable interrupt on EVENTS_SEQEND[1] event
        SEQEND1 5,
        /// Enable or disable interrupt on EVENTS_PWMPERIODEND event
        PWMPERIODEND 6,
        /// Enable or disable interrupt on EVENTS_LOOPSDONE event
        LOOPSDONE 7
    ],
    ENABLE [
        ENABLE 0
    ],
    MODE [
        UPDOWN OFFSET(0) NUMBITS(1) [
            Up = 0,
            UpAndDown = 1
        ]
    ],
    COUNTERTOP [
        COUNTERTOP OFFSET(0) NUMBITS(15) []
    ],
    PRESCALER [
        PRESCALER OFFSET(0) NUMBITS(3) [
            DIV_1 = 0,
            DIV_2 = 1,
            DIV_4 = 2,
            DIV_8 = 3,
            DIV_16 = 4,
            DIV_32 = 5,
            DIV_64 = 6,
            DIV_128 = 7
        ]
    ],
    DECODER [
        /// How a sequence is read from RAM and spread to the compare register
        LOAD OFFSET(0) NUMBITS(2) [
            /// 1st half word (16-bit) used in all PWM channels 0..3
            Common = 0,
            /// 1st half word (16-bit) used in channel 0..1; 2nd word in channel 2..3
            Grouped = 1,
            /// 1st half word (16-bit) in ch.0; 2nd in ch.1; ...; 4th in ch.3
            Individual = 2,
            /// 1st half word (16-bit) in ch.0; 2nd in ch.1; ...; 4th in COUNTERTOP
            Waveform = 3
        ],
        /// Selects source for advancing the active sequence
        MODE OFFSET(8) NUMBITS(1) [
            /// SEQ[n].REFRESH is used to determine loading internal compare registers
            RefreshCount = 0,
            /// NEXTSTEP task causes a new value to be loaded to internal compare registers
            NextStep = 1
        ]
    ],
    LOOP [
        /// Number of playbacks of pattern cycles. 0 to disable.
        CNT OFFSET(0) NUMBITS(16) []
    ],
    EVENT [
        EVENT 0
    ],
    TASK [
        TASK 0
    ],
    SEQ_CNT [
        CNT OFFSET(0) NUMBITS(15) []
    ],
    SEQ_REFRESH [
        CNT OFFSET(0) NUMBITS(24) []
    ],
    SEQ_ENDDELAY [
        CNT OFFSET(0) NUMBITS(24) []
    ]
];

/// State management for the buffer used by DMA.
///
/// The buffer contents describe the PWM configuration. While a DMA transaction
/// is active, the buffer is held in a `DmaSubSliceMutImmut` to uphold
/// soundness requirements.
enum DutyCyclesBuffer {
    Idle(&'static mut [u16]),
    DmaActive(DmaSubSliceMutImmut<'static, u16>),
}

/// Wrapper for managing MMIO for the PWM peripheral.
pub struct PwmRegistersManager {
    /// MMIO registers for the PWM peripheral.
    registers: StaticRef<PwmRegisters>,
    /// Buffer that describes the PWM configuration.
    duty_cycles: OptionalCell<DutyCyclesBuffer>,
}

impl PwmRegistersManager {
    /// Create a DMA-enabled register manager for the PWM peripheral.
    ///
    /// # Safety
    ///
    /// This controls DMA hardware. As such, it must be unique. This requires:
    ///
    /// - This constructor must be called at most once.
    /// - There must not be any other code that accesses the DMA buffer and
    ///   length registers.
    pub unsafe fn new(
        registers: StaticRef<PwmRegisters>,
        duty_cycles: &'static mut [u16; 4],
    ) -> Self {
        Self {
            registers,
            duty_cycles: OptionalCell::new(DutyCyclesBuffer::Idle(duty_cycles)),
        }
    }

    /// Start PWM using the DMA hardware.
    pub fn start(&self, dc_out: u16) {
        // Make sure hardware is idle first (no-op if already idle); the check
        // is in the start of the `stop` method, no reason to check active
        // state twice by looking here first.
        self.stop();

        if let Some(DutyCyclesBuffer::Idle(buf)) = self.duty_cycles.take() {
            // Setup the duty cycles.
            buf[0] = dc_out;

            // SAFETY: The architecture-provided version is correct for the nRF52.
            let fence = unsafe { cortexm4f::dma_fence::CortexMDmaFence::new() };

            // Create the dma slice for the duty cycle buffer. This ensures
            // that we can soundly share it with the DMA hardware.
            //
            // TODO: This is a bit awkward; ideally we would just pass `buf` to
            // a `DmaSliceMutImmut`, but it has no `take` method currently to
            // retrieve the underlying buffer, so we go through the sub slice
            // path so that we can get it back out.
            let dma_slice = DmaSubSliceMutImmut::new(SubSliceMutImmut::from(buf), fence);

            // Provide the buffer pointer to the hardware DMA engine.
            self.registers.seq0.seq_ptr.set(dma_slice.ptr_addr() as u32);
            self.registers.seq0.seq_cnt.write(SEQ_CNT::CNT.val(1));
            self.registers
                .seq0
                .seq_refresh
                .write(SEQ_REFRESH::CNT.val(0));
            self.registers
                .seq0
                .seq_enddelay
                .write(SEQ_ENDDELAY::CNT.val(0));

            // Clear any stale STOPPED event.
            self.registers.events_stopped.write(EVENT::EVENT::CLEAR);

            // Save the dma slice while the DMA hardware may access it.
            self.duty_cycles.set(DutyCyclesBuffer::DmaActive(dma_slice));

            // Start PWM.
            self.registers.tasks_seqstart[0].write(TASK::TASK::SET);
        }
    }

    /// Stop PWM pulse generation and reclaim the duty cycle buffer.
    pub fn stop(&self) {
        if let Some(DutyCyclesBuffer::DmaActive(dma_slice)) = self.duty_cycles.take() {
            // Stop the PWM hardware.
            self.registers.tasks_stop.write(TASK::TASK::SET);

            // n.b., this never fails, we only store a `Mutable` slice in here
            if let SubSliceMutImmut::Mutable(ssm) = dma_slice.take() {
                self.duty_cycles.set(DutyCyclesBuffer::Idle(ssm.take()));
            }
        }
    }
}

pub struct Pwm {
    registers: PwmRegistersManager,
}

impl Pwm {
    pub fn new(registers: PwmRegistersManager) -> Pwm {
        Pwm { registers }
    }

    fn start_pwm(
        &self,
        pin: &nrf5x::pinmux::Pinmux,
        frequency_hz: usize,
        duty_cycle: usize,
    ) -> Result<(), ErrorCode> {
        // If frequency is 0, we can just stop the PWM and have it do nothing.
        if frequency_hz == 0 {
            return self.stop_pwm(pin);
        }

        let prescaler = 0;
        let counter_top = (16000000 / frequency_hz) >> prescaler;

        // Use the passed in duty cycle to calculate the value we pass to the
        // hardware. A 50% duty cycle is half of counter_top, a 10% duty cycle
        // would be 90% of counter_top.
        //
        //                               duty_cycle
        //  dc_out = counter_top * (1 -  ---------- )
        //                                5333333
        let dc_out = counter_top - ((3 * duty_cycle) / frequency_hz);

        // Configure the pin
        self.registers.registers.psel_out[0].set((*pin).into());

        // Start by enabling the peripheral.
        self.registers.registers.enable.write(ENABLE::ENABLE::SET);
        // Want count up mode.
        self.registers.registers.mode.write(MODE::UPDOWN::Up);
        // Disable loop (repeat) mode.
        self.registers.registers.loopreg.write(LOOP::CNT.val(0));
        // Set the decoder settings.
        self.registers
            .registers
            .decoder
            .write(DECODER::LOAD::Common + DECODER::MODE::RefreshCount);
        // Set the prescaler.
        self.registers
            .registers
            .prescaler
            .write(PRESCALER::PRESCALER::DIV_1);
        // Set the value to count to.
        self.registers
            .registers
            .countertop
            .write(COUNTERTOP::COUNTERTOP.val(counter_top as u32));

        // Configure the PWM hardware through the DMA manager.
        self.registers.start(dc_out as u16);

        Ok(())
    }

    fn stop_pwm(&self, _pin: &nrf5x::pinmux::Pinmux) -> Result<(), ErrorCode> {
        self.registers.stop();
        self.registers.registers.enable.write(ENABLE::ENABLE::CLEAR);
        Ok(())
    }
}

impl hil::pwm::Pwm for Pwm {
    type Pin = nrf5x::pinmux::Pinmux;

    fn start(&self, pin: &Self::Pin, frequency: usize, duty_cycle: usize) -> Result<(), ErrorCode> {
        self.start_pwm(pin, frequency, duty_cycle)
    }

    fn stop(&self, pin: &Self::Pin) -> Result<(), ErrorCode> {
        self.stop_pwm(pin)
    }

    fn get_maximum_frequency_hz(&self) -> usize {
        // Counter runs at 16 MHz, and the minimum value for the COUNTERTOP
        // register is 3. 16000000 / 3 = 5333333
        5333333
    }

    fn get_maximum_duty_cycle(&self) -> usize {
        // We use the max frequency as the max duty cycle as well. This makes
        // calculating `dc_out` straightforward.
        5333333
    }
}
