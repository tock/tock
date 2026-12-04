// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! RTC driver, nRF5X-family

use core::cell::Cell;
use kernel::ErrorCode;
use kernel::hil::time::{self, Alarm, Ticks, Time};
use kernel::utilities::StaticRef;
use kernel::utilities::cells::OptionalCell;
use tock_registers_v0::interfaces::{Readable, Writeable};
use tock_registers_v0::registers::{ReadOnly, ReadWrite, WriteOnly};
use tock_registers_v0::{register_bitfields, register_structs};

register_structs! {
    pub RtcRegisters {
        /// Start RTC Counter.
        (0x000 => tasks_start: WriteOnly<u32, Task::Register>),
        /// Stop RTC Counter.
        (0x004 => tasks_stop: WriteOnly<u32, Task::Register>),
        /// Clear RTC Counter.
        (0x008 => tasks_clear: WriteOnly<u32, Task::Register>),
        /// Set COUNTER to 0xFFFFFFF0.
        (0x00C => tasks_trigovrflw: WriteOnly<u32, Task::Register>),
        (0x010 => _reserved0: [u8; 240]),
        /// Event on COUNTER increment.
        (0x100 => events_tick: ReadWrite<u32, Event::Register>),
        /// Event on COUNTER overflow.
        (0x104 => events_ovrflw: ReadWrite<u32, Event::Register>),
        (0x108 => _reserved1: [u8; 56]),
        /// Compare event on CC\[n\] match.
        (0x140 => events_compare: [ReadWrite<u32, Event::Register>; 4]),
        (0x150 => _reserved2: [u8; 436]),
        /// Interrupt enable set register.
        (0x304 => intenset: ReadWrite<u32, Inte::Register>),
        /// Interrupt enable clear register.
        (0x308 => intenclr: ReadWrite<u32, Inte::Register>),
        (0x30C => _reserved3: [u8; 52]),
        /// Configures event enable routing to PPI for each RTC event.
        (0x340 => evten: ReadWrite<u32, Inte::Register>),
        /// Enable events routing to PPI.
        (0x344 => evtenset: ReadWrite<u32, Inte::Register>),
        /// Disable events routing to PPI.
        (0x348 => evtenclr: ReadWrite<u32, Inte::Register>),
        (0x34C => _reserved4),
        /// Current COUNTER value.
        (0x504 => counter: ReadOnly<u32, Counter::Register>),
        /// 12-bit prescaler for COUNTER frequency (32768/(PRESCALER+1)).
        /// Must be written when RTC is stopped.
        (0x508 => prescaler: ReadWrite<u32, Prescaler::Register>),
        (0x50C => _reserved5),
        /// Capture/compare registers.
        (0x540 => cc: [ReadWrite<u32, Counter::Register>; 4]),
        (0x550 => _reserved6),
        /// Peripheral power control.
        (0xFFC => power: ReadWrite<u32>),
        (0x1000 => @END),
    }
}

register_bitfields![u32,
    Inte [
        /// Enable interrupt on TICK event.
        TICK 0,
        /// Enable interrupt on OVRFLW event.
        OVRFLW 1,
        /// Enable interrupt on COMPARE\[0\] event.
        COMPARE0 16,
        /// Enable interrupt on COMPARE\[1\] event.
        COMPARE1 17,
        /// Enable interrupt on COMPARE\[2\] event.
        COMPARE2 18,
        /// Enable interrupt on COMPARE\[3\] event.
        COMPARE3 19
    ],
    Prescaler [
        PRESCALER OFFSET(0) NUMBITS(12)
    ],
    Task [
        ENABLE 0
    ],
    Event [
        READY 0
    ],
    Counter [
        VALUE OFFSET(0) NUMBITS(24)
    ]
];

pub struct Rtc<'a> {
    registers: StaticRef<RtcRegisters>,
    overflow_client: OptionalCell<&'a dyn time::OverflowClient>,
    alarm_client: OptionalCell<&'a dyn time::AlarmClient>,
    enabled: Cell<bool>,
}

impl Rtc<'_> {
    pub const fn new(registers: StaticRef<RtcRegisters>) -> Self {
        Self {
            registers,
            overflow_client: OptionalCell::empty(),
            alarm_client: OptionalCell::empty(),
            enabled: Cell::new(false),
        }
    }

    pub fn handle_interrupt(&self) {
        if self.registers.events_ovrflw.is_set(Event::READY) {
            self.registers.events_ovrflw.write(Event::READY::CLEAR);
            self.overflow_client.map(|client| client.overflow());
        }
        if self.registers.events_compare[0].is_set(Event::READY) {
            self.registers.intenclr.write(Inte::COMPARE0::SET);
            self.registers.events_compare[0].write(Event::READY::CLEAR);
            self.alarm_client.map(|client| {
                client.alarm();
            });
        }
    }
}

impl Time for Rtc<'_> {
    type Frequency = time::Freq32KHz;
    type Ticks = time::Ticks24;

    fn now(&self) -> Self::Ticks {
        Self::Ticks::from(self.registers.counter.read(Counter::VALUE))
    }
}

impl<'a> time::Counter<'a> for Rtc<'a> {
    fn start(&self) -> Result<(), ErrorCode> {
        self.registers.prescaler.write(Prescaler::PRESCALER.val(0));
        self.registers.tasks_start.write(Task::ENABLE::SET);
        self.enabled.set(true);
        Ok(())
    }

    fn stop(&self) -> Result<(), ErrorCode> {
        //self.registers.cc[0].write(Counter::VALUE.val(0));
        self.registers.tasks_stop.write(Task::ENABLE::SET);
        self.enabled.set(false);
        Ok(())
    }

    fn reset(&self) -> Result<(), ErrorCode> {
        self.registers.tasks_clear.write(Task::ENABLE::SET);
        Ok(())
    }

    fn is_running(&self) -> bool {
        self.enabled.get()
    }
}

#[allow(deprecated)]
impl<'a> time::CounterOverflow<'a> for Rtc<'a> {
    fn set_overflow_client(&self, client: &'a dyn time::OverflowClient) {
        self.overflow_client.set(client);
        self.registers.intenset.write(Inte::OVRFLW::SET);
    }
}

impl<'a> Alarm<'a> for Rtc<'a> {
    fn set_alarm_client(&self, client: &'a dyn time::AlarmClient) {
        self.alarm_client.set(client);
    }

    fn set_alarm(&self, reference: Self::Ticks, dt: Self::Ticks) {
        // nRF52 product specification, RTC compare: "If the COUNTER
        // is N, writing N or N+1 to a CC register may not trigger a
        // COMPARE event", but "writing N+2 to a CC register is
        // guaranteed to trigger a COMPARE event at N+2".
        const SYNC_TICS: u32 = 2;
        let regs = &*self.registers;

        let target = reference.wrapping_add(dt);

        // COUNTER keeps ticking (every ~30.5us) while we program CC. If it
        // increments between `self.now()` below and the CC write, CC may end
        // up only 1 (or 0) ahead of the new COUNTER, the COMPARE event may be
        // lost, and the alarm then only fires once COUNTER wraps around
        // 2^24 ticks (~512s) later. Re-read COUNTER after the write: as
        // COUNTER is monotonic, if it is no longer at least SYNC_TICS before
        // CC, rinse and repeat.
        loop {
            let now = self.now();
            let earliest_possible = now.wrapping_add(Self::Ticks::from(SYNC_TICS));

            let expire = if !now.within_range(reference, target)
                || target.wrapping_sub(now).into_u32() <= SYNC_TICS
            {
                earliest_possible
            } else {
                target
            };

            regs.cc[0].write(Counter::VALUE.val(expire.into_u32()));
            regs.events_compare[0].write(Event::READY::CLEAR);
            regs.intenset.write(Inte::COMPARE0::SET);

            let after = self.now();
            if after.within_range(now, expire) && expire.wrapping_sub(after).into_u32() >= SYNC_TICS
            {
                return;
            }

            if regs.events_compare[0].is_set(Event::READY) {
                return;
            }
        }
    }

    fn get_alarm(&self) -> Self::Ticks {
        Self::Ticks::from(self.registers.cc[0].read(Counter::VALUE))
    }

    fn disarm(&self) -> Result<(), ErrorCode> {
        let regs = &*self.registers;
        regs.intenclr.write(Inte::COMPARE0::SET);
        regs.events_compare[0].write(Event::READY::CLEAR);
        Ok(())
    }

    fn is_armed(&self) -> bool {
        self.registers.intenset.is_set(Inte::COMPARE0)
    }

    fn minimum_dt(&self) -> Self::Ticks {
        // TODO: not tested, arbitrary value
        Self::Ticks::from(10)
    }
}
