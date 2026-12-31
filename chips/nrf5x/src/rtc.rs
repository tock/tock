// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! RTC driver, nRF5X-family

use core::cell::Cell;
use kernel::ErrorCode;
use kernel::hil::time::{self, Alarm, Ticks, Time};
use kernel::utilities::cells::OptionalCell;
use tock_registers::{Read, Write, register_bitfields, register_map_mmio32};

register_map_mmio32! {
    pub registers {
        /// Start RTC Counter.
        0x000 => tasks_start: Task::Register { Write },
        /// Stop RTC Counter.
        0x004 => tasks_stop: Task::Register { Write },
        /// Clear RTC Counter.
        0x008 => tasks_clear: Task::Register { Write },
        /// Set COUNTER to 0xFFFFFFF0.
        0x00C => tasks_trigovrflw: Task::Register { Write },
        0x010 => _,
        /// Event on COUNTER increment.
        0x100 => events_tick: Event::Register { Read, Write },
        /// Event on COUNTER overflow.
        0x104 => events_ovrflw: Event::Register { Read, Write },
        0x108 => _,
        /// Compare event on CC\[0\] match. CC\[1\] to CC\[3\] are unused.
        0x140 => events_compare0: Event::Register { Read, Write },
        0x144 => _,
        /// Interrupt enable set register.
        0x304 => intenset: Inte::Register { Read, Write },
        /// Interrupt enable clear register.
        0x308 => intenclr: Inte::Register { Read, Write },
        0x30C => _,
        /// Configures event enable routing to PPI for each RTC event.
        0x340 => evten: Inte::Register { Read, Write },
        /// Enable events routing to PPI.
        0x344 => evtenset: Inte::Register { Read, Write },
        /// Disable events routing to PPI.
        0x348 => evtenclr: Inte::Register { Read, Write },
        0x34C => _,
        /// Current COUNTER value.
        0x504 => counter: Counter::Register { Read },
        /// 12-bit prescaler for COUNTER frequency (32768/(PRESCALER+1)).
        /// Must be written when RTC is stopped.
        0x508 => prescaler: Prescaler::Register { Read, Write },
        0x50C => _,
        /// Capture/compare register 0.
        0x540 => cc0: Counter::Register { Read, Write },
        0x544 => _,
        /// Peripheral power control.
        0xFFC => power: u32 { Read, Write },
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

pub struct Rtc<'a, R: registers::Interface = registers::Real> {
    registers: R,
    overflow_client: OptionalCell<&'a dyn time::OverflowClient>,
    alarm_client: OptionalCell<&'a dyn time::AlarmClient>,
    enabled: Cell<bool>,
}

impl<R: registers::Interface> Rtc<'_, R> {
    pub const fn new(registers: R) -> Self {
        Self {
            registers,
            overflow_client: OptionalCell::empty(),
            alarm_client: OptionalCell::empty(),
            enabled: Cell::new(false),
        }
    }

    pub fn handle_interrupt(&self) {
        if self.registers.events_ovrflw().is_set(Event::READY) {
            self.registers.events_ovrflw().write(Event::READY::CLEAR);
            self.overflow_client.map(|client| client.overflow());
        }
        if self.registers.events_compare0().is_set(Event::READY) {
            self.registers.intenclr().write(Inte::COMPARE0::SET);
            self.registers.events_compare0().write(Event::READY::CLEAR);
            self.alarm_client.map(|client| {
                client.alarm();
            });
        }
    }
}

impl<R: registers::Interface> Time for Rtc<'_, R> {
    type Frequency = time::Freq32KHz;
    type Ticks = time::Ticks24;

    fn now(&self) -> Self::Ticks {
        Self::Ticks::from(self.registers.counter().read(Counter::VALUE))
    }
}

impl<'a, R: registers::Interface> time::Counter<'a> for Rtc<'a, R> {
    fn start(&self) -> Result<(), ErrorCode> {
        self.registers
            .prescaler()
            .write(Prescaler::PRESCALER.val(0));
        self.registers.tasks_start().write(Task::ENABLE::SET);
        self.enabled.set(true);
        Ok(())
    }

    fn stop(&self) -> Result<(), ErrorCode> {
        //self.registers.cc0().write(Counter::VALUE.val(0));
        self.registers.tasks_stop().write(Task::ENABLE::SET);
        self.enabled.set(false);
        Ok(())
    }

    fn reset(&self) -> Result<(), ErrorCode> {
        self.registers.tasks_clear().write(Task::ENABLE::SET);
        Ok(())
    }

    fn is_running(&self) -> bool {
        self.enabled.get()
    }
}

#[allow(deprecated)]
impl<'a, R: registers::Interface> time::CounterOverflow<'a> for Rtc<'a, R> {
    fn set_overflow_client(&self, client: &'a dyn time::OverflowClient) {
        self.overflow_client.set(client);
        self.registers.intenset().write(Inte::OVRFLW::SET);
    }
}

impl<'a, R: registers::Interface> Alarm<'a> for Rtc<'a, R> {
    fn set_alarm_client(&self, client: &'a dyn time::AlarmClient) {
        self.alarm_client.set(client);
    }

    fn set_alarm(&self, reference: Self::Ticks, dt: Self::Ticks) {
        // nRF52 product specification, RTC compare: "If the COUNTER
        // is N, writing N or N+1 to a CC register may not trigger a
        // COMPARE event", but "writing N+2 to a CC register is
        // guaranteed to trigger a COMPARE event at N+2".
        const SYNC_TICS: u32 = 2;
        let regs = &self.registers;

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

            regs.cc0().write(Counter::VALUE.val(expire.into_u32()));
            regs.events_compare0().write(Event::READY::CLEAR);
            regs.intenset().write(Inte::COMPARE0::SET);

            let after = self.now();
            if after.within_range(now, expire) && expire.wrapping_sub(after).into_u32() >= SYNC_TICS
            {
                return;
            }

            if regs.events_compare0().is_set(Event::READY) {
                return;
            }
        }
    }

    fn get_alarm(&self) -> Self::Ticks {
        Self::Ticks::from(self.registers.cc0().read(Counter::VALUE))
    }

    fn disarm(&self) -> Result<(), ErrorCode> {
        let regs = &self.registers;
        regs.intenclr().write(Inte::COMPARE0::SET);
        regs.events_compare0().write(Event::READY::CLEAR);
        Ok(())
    }

    fn is_armed(&self) -> bool {
        self.registers.intenset().is_set(Inte::COMPARE0)
    }

    fn minimum_dt(&self) -> Self::Ticks {
        // TODO: not tested, arbitrary value
        Self::Ticks::from(10)
    }
}

#[cfg(test)]
mod tests {
    //! Tests of the alarm implementation against a simulated RTC.
    //!
    //! COUNTER runs asynchronously to the CPU, so it may increment between any
    //! two register accesses. The simulator makes this deterministic: time only
    //! passes when a test says so, either explicitly or just before a chosen
    //! register access made by the driver.

    extern crate std;

    use super::*;
    use std::cell::RefCell;
    use std::vec::Vec;
    use tock_registers::{FakeRegister, Safe};

    struct FakeRtc(RefCell<SimRtc>);

    /// Implements all registers by forwarding accesses, by name, to [`SimRtc`].
    macro_rules! fake_registers {
        ($($name:ident: $type:ty,)*) => {
            impl registers::Interface for FakeRtc {
                $(
                    type $name<'s> = FakeRegister<&'s Self, $type, Safe, Safe>;
                    fn $name(&self) -> Self::$name<'_> {
                        FakeRegister::new(self)
                            .on_read(|sim| sim.0.borrow_mut().read(stringify!($name)))
                            .on_write(|sim, val| sim.0.borrow_mut().write(stringify!($name), val))
                    }
                )*
            }
        };
    }

    fake_registers! {
        tasks_start: Task::Register,
        tasks_stop: Task::Register,
        tasks_clear: Task::Register,
        tasks_trigovrflw: Task::Register,
        events_tick: Event::Register,
        events_ovrflw: Event::Register,
        events_compare0: Event::Register,
        intenset: Inte::Register,
        intenclr: Inte::Register,
        evten: Inte::Register,
        evtenset: Inte::Register,
        evtenclr: Inte::Register,
        counter: Counter::Register,
        prescaler: Prescaler::Register,
        cc0: Counter::Register,
        power: u32,
    }

    const COUNTER_MASK: u32 = 0x00FF_FFFF;
    const COMPARE0_BIT: u32 = 1 << 16;

    /// The parts of the RTC peripheral used to implement [`Alarm`].
    #[derive(Default)]
    struct SimRtc {
        /// Ticks since the start of the test. Unlike COUNTER, does not wrap.
        elapsed: u32,
        counter: u32,
        cc0: u32,
        inten: u32,
        compare0_event: bool,
        /// Skip the next match, as CC was written too close to COUNTER.
        skip_match: bool,
        /// Number of register accesses so far.
        accesses: usize,
        /// `(n, ticks)`: `ticks` pass just before the `n`th register access.
        delays: Vec<(usize, u32)>,
    }

    impl SimRtc {
        fn tick(&mut self) {
            self.elapsed += 1;
            self.counter = (self.counter + 1) & COUNTER_MASK;
            if self.counter == self.cc0
                && !core::mem::take(&mut self.skip_match)
                && self.inten & COMPARE0_BIT != 0
            {
                self.compare0_event = true;
            }
        }

        fn access(&mut self) {
            let ticks = self
                .delays
                .iter()
                .filter(|(n, _)| *n == self.accesses)
                .map(|(_, ticks)| ticks)
                .sum();
            for _ in 0..ticks {
                self.tick();
            }
            self.accesses += 1;
        }

        fn read(&mut self, register: &str) -> u32 {
            self.access();
            match register {
                "counter" => self.counter,
                "cc0" => self.cc0,
                "events_compare0" => self.compare0_event.into(),
                "intenset" | "intenclr" => self.inten,
                // Not used by the driver, and thus left at their reset values.
                "events_ovrflw" | "evten" => 0,
                _ => panic!("read of unsimulated register {register}"),
            }
        }

        fn write(&mut self, register: &str, value: u32) {
            self.access();
            match register {
                "cc0" => {
                    self.cc0 = value & COUNTER_MASK;
                    // "If the COUNTER is N, writing N or N+1 to a CC register
                    // may not trigger a COMPARE event". Assume the worst.
                    // Writing N needs no special handling, as `tick` only
                    // matches when COUNTER changes.
                    self.skip_match = self.cc0 == (self.counter + 1) & COUNTER_MASK;
                }
                "events_compare0" => self.compare0_event = value != 0,
                "intenset" => self.inten |= value,
                "intenclr" => self.inten &= !value,
                _ => panic!("write to unsimulated register {register}"),
            }
        }
    }

    #[derive(Default)]
    struct Client {
        fired: Cell<bool>,
    }

    impl time::AlarmClient for Client {
        fn alarm(&self) {
            assert!(!self.fired.replace(true), "alarm fired twice");
        }
    }

    /// A simulated RTC, with COUNTER at `counter`.
    fn sim(counter: u32, delays: &[(usize, u32)]) -> FakeRtc {
        FakeRtc(RefCell::new(SimRtc {
            counter,
            delays: delays.to_vec(),
            ..Default::default()
        }))
    }

    /// Let time pass until `client` fires or `deadline` has elapsed, delivering
    /// interrupts to the driver. Returns when the alarm fired.
    fn run_until(rtc: &Rtc<'_, &FakeRtc>, client: &Client, deadline: u32) -> Option<u32> {
        loop {
            let pending = {
                let sim = rtc.registers.0.borrow();
                sim.compare0_event && sim.inten & COMPARE0_BIT != 0
            };
            if pending {
                rtc.handle_interrupt();
            }
            if client.fired.get() {
                return Some(rtc.registers.0.borrow().elapsed);
            }
            if rtc.registers.0.borrow().elapsed >= deadline {
                return None;
            }
            rtc.registers.0.borrow_mut().tick();
        }
    }

    /// Set an alarm expiring `remaining` ticks from now (or in the past, if
    /// negative) and check that it fires, neither early nor late.
    fn check_alarm(counter: u32, remaining: i32, delays: &[(usize, u32)]) {
        const SINCE_REFERENCE: u32 = 100;

        let sim = sim(counter, delays);
        let client = Client::default();
        let rtc = Rtc::new(&sim);
        rtc.set_alarm_client(&client);

        let reference = time::Ticks24::from(counter.wrapping_sub(SINCE_REFERENCE));
        let dt = time::Ticks24::from(SINCE_REFERENCE.strict_add_signed(remaining));
        rtc.set_alarm(reference, dt);

        // CC must be at least two ticks ahead of COUNTER, so an alarm that has
        // (nearly) expired may be up to two ticks late.
        let expiry = remaining.max(0) as u32;
        let deadline = expiry.max(sim.0.borrow().elapsed) + 2;
        let fired = run_until(&rtc, &client, deadline);
        assert!(
            fired.is_some_and(|at| at >= expiry),
            "COUNTER {counter:#x}, alarm in {remaining} ticks, delays {delays:?}: \
             fired at {fired:?}, expected within {expiry}..={deadline}"
        );
    }

    #[test]
    fn alarm_fires_on_time() {
        for counter in [5000, COUNTER_MASK - 5] {
            for remaining in [3, 10, 1000] {
                check_alarm(counter, remaining, &[]);
            }
        }
    }

    /// The alarm must not be lost if COUNTER increments while it is being set.
    ///
    /// If CC ends up too close to COUNTER, there may be no COMPARE event until
    /// COUNTER wraps around, 512 seconds later. Try alarms around the current
    /// time, with time passing before any one or two register accesses.
    #[test]
    fn alarm_not_lost_when_counter_increments_in_set_alarm() {
        // Enough to cover two attempts at programming the alarm.
        const ACCESSES: usize = 12;

        // Start close enough to COUNTER wrapping around to cover that as well.
        let counter = COUNTER_MASK - 3;

        for remaining in -1..=4 {
            for first in 0..ACCESSES {
                for second in first..ACCESSES {
                    for ticks in 1..=2 {
                        check_alarm(counter, remaining, &[(first, ticks), (second, 1)]);
                    }
                }
            }
        }
    }

    #[test]
    fn is_armed_until_fired_or_disarmed() {
        let sim = sim(5000, &[]);
        let client = Client::default();
        let rtc = Rtc::new(&sim);
        rtc.set_alarm_client(&client);
        assert!(!rtc.is_armed());

        rtc.set_alarm(rtc.now(), time::Ticks24::from(10));
        assert!(rtc.is_armed());
        assert_eq!(rtc.disarm(), Ok(()));
        assert!(!rtc.is_armed());
        assert_eq!(run_until(&rtc, &client, 20), None);

        rtc.set_alarm(rtc.now(), time::Ticks24::from(10));
        assert!(rtc.is_armed());
        assert!(run_until(&rtc, &client, 40).is_some());
        assert!(!rtc.is_armed());
    }
}
