// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Cortex-M SysTick Timer

use core::cell::Cell;
use tock_registers_v0::fields::FieldValue;
use tock_registers_v0::{Mmio32, Read, Write, register_bitfields, register_map_mmio32};

use core::num::NonZeroU32;

/// The `SysTickFrequencyCapability` allows the holder to change the Cortex-M
/// SysTick `hertz` field.
pub unsafe trait SysTickFrequencyCapability {}

register_map_mmio32! {
    registers {
        0 => syst_csr: ControlAndStatus::Register { Read, Write },
        4 => syst_rvr: ReloadValue::Register { Read, Write },
        8 => syst_cvr: CurrentValue::Register { Read, Write },
        12 => syst_calib: CalibrationValue::Register { Read },
    }
}

use registers::Interface;

register_bitfields![u32,
    ControlAndStatus [
        /// Returns 1 if timer counted to 0 since last time this was read.
        COUNTFLAG 16,

        /// Clock source is (0) External Clock or (1) Processor Clock.
        CLKSOURCE 2,

        /// Set to 1 to enable SysTick exception request.
        TICKINT 1,

        /// Enable the counter (1 == Enabled).
        ENABLE 0
    ],

    ReloadValue [
        /// Value loaded to `syst_csr` when counter is enabled and reaches 0.
        RELOAD          OFFSET(0)  NUMBITS(24)
    ],

    CurrentValue [
        /// Reads current value. Write of any value sets to 0.
        CURRENT         OFFSET(0)  NUMBITS(24)
    ],

    CalibrationValue [
        /// 0 if device provides reference clock to processor.
        NOREF           OFFSET(31) NUMBITS(1),

        /// 0 if TENMS value is exact, 1 if inexact or not given.
        SKEW            OFFSET(30) NUMBITS(1),

        /// Reload value for 10ms ticks, or 0 if no calibration.
        TENMS           OFFSET(0)  NUMBITS(24)
    ]
];

/// The ARM Cortex-M SysTick peripheral.
///
/// Documented in the Cortex-MX Devices Generic User Guide, Chapter 4.4.
pub struct SysTick<R: registers::Interface = registers::Real> {
    hertz: Cell<u32>,
    external_clock: bool,
    registers: R,
}

fn systick_base() -> Mmio32 {
    Mmio32::from_addr(0xE000E010)
}

impl SysTick {
    /// Initialize the `SysTick` with default values.
    ///
    /// Use this constructor if the core implementation has a pre-calibration
    /// value in hardware.
    ///
    /// # Safety
    ///
    /// This must be a Cortex-M chip.
    pub unsafe fn new() -> SysTick {
        let mmio = systick_base();
        SysTick {
            hertz: Cell::new(0),
            external_clock: false,
            // Safety:
            // 1. The caller guaranteed this is a Cortex-M chip, and all
            //    Cortex-M chips have a SysTick at `systick_base`.
            // 2. `registers` was defined correctly.
            // 3. SysTick register races cannot cause UB.
            registers: unsafe { registers::Real::new(mmio) },
        }
    }

    /// Initialize the `SysTick` with an explicit clock speed.
    ///
    /// Use this constructor if the core implementation does not have a
    /// pre-calibration value.
    ///
    /// * `clock_speed` - the frequency of SysTick tics in Hertz. For example,
    ///   if the SysTick is driven by the CPU clock, it is simply the CPU
    ///   speed.
    ///
    /// # Safety
    ///
    /// This must be a Cortex-M chip.
    pub unsafe fn new_with_calibration(clock_speed: u32) -> SysTick {
        // Safety: The caller guaranteed this is a Cortex-M chip.
        let out = unsafe { Self::new() };
        out.hertz.set(clock_speed);
        out
    }

    /// Initialize the `SysTick` with an explicit clock speed and external
    /// source.
    ///
    /// Use this constructor if the core implementation does not have a
    /// pre-calibration value and you need an external clock source for the
    /// Systick.
    ///
    /// * `clock_speed` - the frequency of SysTick tics in Hertz. For example,
    ///   if the SysTick is driven by the CPU clock, it is simply the CPU
    ///   speed.
    ///
    /// # Safety
    ///
    /// This must be a Cortex-M chip.
    pub unsafe fn new_with_calibration_and_external_clock(clock_speed: u32) -> SysTick {
        // Safety: The caller guaranteed this is a Cortex-M chip.
        let mut res = unsafe { SysTick::new() };
        res.hertz.set(clock_speed);
        res.external_clock = true;
        res
    }

    // Return the tic frequency in hertz.
    //
    // If the value is configured by the user using the `new_with_calibration`
    // constructor return `self.hertz`. Otherwise, compute the frequency using
    // the calibration value that is set in hardware.
    fn hertz(&self) -> u32 {
        let hz = self.hertz.get();
        if hz != 0 {
            hz
        } else {
            // The `tenms` register is the reload value for 10ms, so
            // Hertz = number of tics in 1 second = tenms * 100
            let tenms = self.registers.syst_calib().read(CalibrationValue::TENMS);
            tenms * 100
        }
    }

    /// Modifies the locally stored frequency.
    ///
    /// # Important
    ///
    /// This function does not change the actual systick frequency. This
    /// function must be called only while the clock is not armed. When
    /// changing the hardware systick frequency, the reload value register
    /// should be updated and the current value register should be reset, in
    /// order for the tick count to match the current frequency.
    pub fn set_hertz(&self, clock_speed: u32, _capability: &dyn SysTickFrequencyCapability) {
        self.hertz.set(clock_speed);
    }

    /// Set the reload value (`SYST_RVR`).
    ///
    /// This doesn't write `SYST_CVR`, so it takes effect only once the
    /// counter next wraps on its own rather than immediately.
    pub fn reload(&self, reload_value: u32) {
        self.registers
            .syst_rvr()
            .write(ReloadValue::RELOAD.val(reload_value));
    }
}

impl kernel::platform::scheduler_timer::SchedulerTimer for SysTick {
    fn start(&self, us: NonZeroU32) {
        let reload = {
            // We need to convert from microseconds to native tics, which could
            // overflow in 32-bit arithmetic. So we convert to 64-bit. 64-bit
            // division is an expensive subroutine, but if `us` is a power of
            // 10 the compiler will simplify it with the 1_000_000 divisor
            // instead.
            let us = us.get() as u64;
            let hertz = self.hertz() as u64;

            hertz * us / 1_000_000
        };
        let clock_source: FieldValue<u32, self::ControlAndStatus::Register> = if self.external_clock
        {
            // CLKSOURCE 0 --> external clock
            ControlAndStatus::CLKSOURCE::CLEAR
        } else {
            // CLKSOURCE 1 --> internal clock
            ControlAndStatus::CLKSOURCE::SET
        };

        // n.b.: 4.4.5 'hints and tips' suggests setting reload before value
        self.reload(reload as u32);
        self.registers.syst_cvr().set(0);

        // OK, arm it. We really just need to set the TICKINT bit here, but
        // can't use modify() because readying the CSR register will throw away
        // evidence of expiration if one occurred, so we re-write entire value
        // instead.
        self.registers
            .syst_csr()
            .write(ControlAndStatus::TICKINT::SET + ControlAndStatus::ENABLE::SET + clock_source);
    }

    fn reset(&self) {
        self.registers.syst_csr().set(0);
        self.registers.syst_rvr().set(0);
        self.registers.syst_cvr().set(0);
    }

    fn arm(&self) {
        let clock_source: FieldValue<u32, self::ControlAndStatus::Register> = if self.external_clock
        {
            // CLKSOURCE 0 --> external clock
            ControlAndStatus::CLKSOURCE::CLEAR
        } else {
            // CLKSOURCE 1 --> internal clock
            ControlAndStatus::CLKSOURCE::SET
        };

        // We really just need to set the TICKINT bit here, but can't `modify()`
        // because readying the CSR register will throw away evidence of
        // expiration if one occurred, so we re-write entire value instead.
        self.registers
            .syst_csr()
            .write(ControlAndStatus::TICKINT::SET + ControlAndStatus::ENABLE::SET + clock_source);
    }

    fn disarm(&self) {
        let clock_source: FieldValue<u32, self::ControlAndStatus::Register> = if self.external_clock
        {
            // CLKSOURCE 0 --> external clock
            ControlAndStatus::CLKSOURCE::CLEAR
        } else {
            // CLKSOURCE 1 --> internal clock
            ControlAndStatus::CLKSOURCE::SET
        };

        // We really just need to set the TICKINT bit here, but can't `modify()`
        // because readying the CSR register will throw away evidence of
        // expiration if one occurred, so we re-write entire value instead.
        self.registers
            .syst_csr()
            .write(ControlAndStatus::TICKINT::CLEAR + ControlAndStatus::ENABLE::SET + clock_source);
    }

    fn get_remaining_us(&self) -> Option<NonZeroU32> {
        // use u64 in case of overflow when multiplying by 1,000,000
        let tics = self.registers.syst_cvr().read(CurrentValue::CURRENT) as u64;
        let syst_csr = self.registers.syst_csr();
        if syst_csr.is_set(ControlAndStatus::COUNTFLAG) {
            None
        } else {
            let hertz = self.hertz() as u64;
            NonZeroU32::new(((tics * 1_000_000) / hertz) as u32)
        }
    }
}
