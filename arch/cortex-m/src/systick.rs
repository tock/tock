// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2022.

//! Cortex-M SysTick Timer

use core::cell::Cell;
use kernel::utilities::StaticRef;
use tock_registers_v0::fields::FieldValue;
use tock_registers_v0::interfaces::{Readable, Writeable};
use tock_registers_v0::register_bitfields;
use tock_registers_v0::registers::{ReadOnly, ReadWrite};

use core::num::NonZeroU32;

/// The `SysTickFrequencyCapability` allows the holder to change the Cortex-M
/// SysTick frequency of a [`SysTick<DynamicHz>`].
pub unsafe trait SysTickFrequencyCapability {}

#[repr(C)]
struct SystickRegisters {
    syst_csr: ReadWrite<u32, ControlAndStatus::Register>,
    syst_rvr: ReadWrite<u32, ReloadValue::Register>,
    syst_cvr: ReadWrite<u32, CurrentValue::Register>,
    syst_calib: ReadOnly<u32, CalibrationValue::Register>,
}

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
        /// Value loaded to `syst_cvr` when counter is enabled and reaches 0.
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

/// Largest value the 24-bit `SYST_RVR` register can hold.
const MAX_RELOAD: u32 = 0x00FF_FFFF;

/// The source of the SysTick tic frequency.
///
/// The SysTick driver needs to convert between microseconds and native tics.
/// This trait enables the systick implementation to be optimized if the
/// frequency is known and fixed.
pub trait SysTickFrequency {
    /// The tic frequency in Hertz.
    fn hertz(&self) -> u32;

    /// Convert a number of tics to microseconds.
    fn tics_to_us(&self, tics: u32) -> u32;

    /// Convert a number of microseconds to tics.
    fn us_to_tics(&self, us: u32) -> u32;
}

/// Convert tics to microseconds using only 32-bit arithmetic.
///
/// `tics * 1_000_000 / hertz` overflows a u32, so split it on millisecond
/// boundaries instead:
///
/// ```text
/// us = (tics / tics_per_ms) * 1000 + ((tics % tics_per_ms) * 1000) / tics_per_ms
/// ```
///
/// This is exact, and since `tics % tics_per_ms < tics_per_ms`, the second
/// product is less than `hertz` and cannot overflow.
///
/// `tics_per_ms` must be non-zero.
fn tics_to_us_khz(tics: u32, tics_per_ms: u32) -> u32 {
    let ms = tics / tics_per_ms;
    let rem = tics % tics_per_ms;
    ms.saturating_mul(1000)
        .saturating_add((rem * 1000) / tics_per_ms)
}

/// Convert microseconds to tics using only 32-bit arithmetic.
///
/// Uses the same millisecond split as [`tics_to_us_khz`]:
///
/// ```text
/// tics = (us / 1000) * tics_per_ms + ((us % 1000) * tics_per_ms) / 1000
/// ```
///
/// This is exact, and since `us % 1000 < 1000`, the second product is less
/// than `hertz` and cannot overflow.
fn us_to_tics_khz(us: u32, tics_per_ms: u32) -> u32 {
    let ms = us / 1000;
    let rem = us % 1000;
    ms.saturating_mul(tics_per_ms)
        .saturating_add((rem * tics_per_ms) / 1000)
}

/// Return the number of tics per millisecond if `hertz` is a non-zero whole
/// number of kHz.
fn whole_tics_per_ms(hertz: u32) -> Option<u32> {
    let tics_per_ms = hertz / 1000;
    if tics_per_ms != 0 && tics_per_ms * 1000 == hertz {
        Some(tics_per_ms)
    } else {
        None
    }
}

/// Convert tics to microseconds for a frequency only known at runtime.
///
/// Uses 32-bit arithmetic when `hertz` is a whole number of kHz, and falls
/// back to 64-bit arithmetic otherwise. Returns 0 if `hertz` is 0.
fn runtime_tics_to_us(tics: u32, hertz: u32) -> u32 {
    match whole_tics_per_ms(hertz) {
        Some(tics_per_ms) => tics_to_us_khz(tics, tics_per_ms),
        None => {
            let tics = tics as u64;
            let hertz = hertz as u64;
            let us = (tics * 1_000_000).checked_div(hertz);
            if let Some(us) = us {
                us.min(u32::MAX as u64) as u32
            } else {
                0
            }
        }
    }
}

/// Convert microseconds to tics for a frequency only known at runtime.
///
/// Uses 32-bit arithmetic when `hertz` is a whole number of kHz, and falls
/// back to 64-bit arithmetic otherwise.
fn runtime_us_to_tics(us: u32, hertz: u32) -> u32 {
    match whole_tics_per_ms(hertz) {
        Some(tics_per_ms) => us_to_tics_khz(us, tics_per_ms),
        None => {
            let hertz = hertz as u64;
            let us = us as u64;
            (hertz * us / 1_000_000).min(u32::MAX as u64) as u32
        }
    }
}

/// A SysTick frequency fixed at compile time.
///
/// `HZ` must be a non-zero multiple of 1 kHz; any other value is a compile
/// error. With a constant frequency, all microsecond/tic conversions can
/// compile to just multiplications and shifts.
pub struct FixedHz<const HZ: u32>;

impl<const HZ: u32> FixedHz<HZ> {
    /// Validate `HZ` is a multiple of 1000, otherwise don't compile.
    const TICS_PER_MS: u32 = {
        assert!(
            HZ >= 1000 && HZ % 1000 == 0,
            "FixedHz frequency must be a non-zero multiple of 1 kHz"
        );
        HZ / 1000
    };
}

impl<const HZ: u32> SysTickFrequency for FixedHz<HZ> {
    fn hertz(&self) -> u32 {
        HZ
    }

    fn tics_to_us(&self, tics: u32) -> u32 {
        // We know we can use the kHz version, which forces 32-bit math.
        tics_to_us_khz(tics, Self::TICS_PER_MS)
    }

    fn us_to_tics(&self, us: u32) -> u32 {
        // We know we can use the kHz version, which forces 32-bit math.
        us_to_tics_khz(us, Self::TICS_PER_MS)
    }
}

/// A SysTick frequency read from the `SYST_CALIB.TENMS` register.
///
/// Use this if the core implementation has a pre-calibration value in
/// hardware.
pub struct HardwareCalibrated;

impl SysTickFrequency for HardwareCalibrated {
    fn hertz(&self) -> u32 {
        // The `tenms` register is the reload value for 10ms, so
        // Hertz = number of tics in 1 second = tenms * 100
        let tenms = SYSTICK_BASE.syst_calib.read(CalibrationValue::TENMS);
        tenms * 100
    }

    fn tics_to_us(&self, tics: u32) -> u32 {
        runtime_tics_to_us(tics, self.hertz())
    }

    fn us_to_tics(&self, us: u32) -> u32 {
        runtime_us_to_tics(us, self.hertz())
    }
}

/// A SysTick frequency set at runtime.
///
/// Use this only if the SysTick clock can change while the kernel runs. If
/// the frequency is known at compile time, [`FixedHz`] is smaller and faster.
pub struct DynamicHz {
    hertz: Cell<u32>,
}

impl DynamicHz {
    pub const fn new(hertz: u32) -> Self {
        Self {
            hertz: Cell::new(hertz),
        }
    }
}

impl SysTickFrequency for DynamicHz {
    fn hertz(&self) -> u32 {
        self.hertz.get()
    }

    fn tics_to_us(&self, tics: u32) -> u32 {
        runtime_tics_to_us(tics, self.hertz())
    }

    fn us_to_tics(&self, us: u32) -> u32 {
        runtime_us_to_tics(us, self.hertz())
    }
}

/// The ARM Cortex-M SysTick peripheral.
///
/// Documented in the Cortex-MX Devices Generic User Guide, Chapter 4.4.
///
/// - `F` specifies if the frequency is fixed, read from the calibration
///   register, or set at runtime.
/// - `EXTERNAL_CLOCK` is `true` if there is an external reference clock.
pub struct SysTick<F: SysTickFrequency = HardwareCalibrated, const EXTERNAL_CLOCK: bool = false> {
    frequency: F,
}

const BASE_ADDR: *const SystickRegisters = 0xE000E010 as *const SystickRegisters;
const SYSTICK_BASE: StaticRef<SystickRegisters> = unsafe { StaticRef::new(BASE_ADDR) };

impl<const EXTERNAL_CLOCK: bool> SysTick<HardwareCalibrated, EXTERNAL_CLOCK> {
    /// Initialize the `SysTick` using the frequency calibration value in
    /// hardware.
    pub fn new() -> Self {
        Self {
            frequency: HardwareCalibrated,
        }
    }
}

impl<const EXTERNAL_CLOCK: bool> SysTick<DynamicHz, EXTERNAL_CLOCK> {
    /// Initialize the `SysTick` with a frequency that can be changed at
    /// runtime.
    pub fn new_dynamic_frequency(hertz: u32) -> Self {
        Self {
            frequency: DynamicHz::new(hertz),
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
        self.frequency.hertz.set(clock_speed);
    }
}

impl<const HZ: u32, const EXTERNAL_CLOCK: bool> SysTick<FixedHz<HZ>, EXTERNAL_CLOCK> {
    /// Initialize the `SysTick` at a frequency fixed at compile time.
    pub fn new_fixed_frequency() -> Self {
        Self { frequency: FixedHz }
    }
}

impl<F: SysTickFrequency, const EXTERNAL_CLOCK: bool> SysTick<F, EXTERNAL_CLOCK> {
    /// The `CLKSOURCE` setting for this SysTick's `EXTERNAL_CLOCK` parameter.
    const CLOCK_SOURCE: FieldValue<u32, ControlAndStatus::Register> = if EXTERNAL_CLOCK {
        // CLKSOURCE 0 --> external clock
        ControlAndStatus::CLKSOURCE::CLEAR
    } else {
        // CLKSOURCE 1 --> internal clock
        ControlAndStatus::CLKSOURCE::SET
    };

    /// Convert microseconds to a SysTick reload value for this frequency,
    /// saturating at the largest value `SYST_RVR` can hold.
    pub fn us_to_reload(&self, us: u32) -> u32 {
        self.frequency.us_to_tics(us).min(MAX_RELOAD)
    }

    /// Set the reload value (`SYST_RVR`).
    ///
    /// This doesn't write `SYST_CVR`, so it takes effect only once the
    /// counter next wraps on its own rather than immediately.
    pub fn reload(&self, reload_value: u32) {
        SYSTICK_BASE
            .syst_rvr
            .write(ReloadValue::RELOAD.val(reload_value));
    }
}

impl<F: SysTickFrequency, const EXTERNAL_CLOCK: bool>
    kernel::platform::scheduler_timer::SchedulerTimer for SysTick<F, EXTERNAL_CLOCK>
{
    fn start(&self, us: NonZeroU32) {
        let reload = self.us_to_reload(us.get());

        // n.b.: 4.4.5 'hints and tips' suggests setting reload before value
        self.reload(reload);
        SYSTICK_BASE.syst_cvr.set(0);

        // OK, arm it. We really just need to set the TICKINT bit here, but
        // can't use modify() because readying the CSR register will throw away
        // evidence of expiration if one occurred, so we re-write entire value
        // instead.
        SYSTICK_BASE.syst_csr.write(
            ControlAndStatus::TICKINT::SET + ControlAndStatus::ENABLE::SET + Self::CLOCK_SOURCE,
        );
    }

    fn reset(&self) {
        SYSTICK_BASE.syst_csr.set(0);
        SYSTICK_BASE.syst_rvr.set(0);
        SYSTICK_BASE.syst_cvr.set(0);
    }

    fn arm(&self) {
        // We really just need to set the TICKINT bit here, but can't `modify()`
        // because readying the CSR register will throw away evidence of
        // expiration if one occurred, so we re-write entire value instead.
        SYSTICK_BASE.syst_csr.write(
            ControlAndStatus::TICKINT::SET + ControlAndStatus::ENABLE::SET + Self::CLOCK_SOURCE,
        );
    }

    fn disarm(&self) {
        // We really just need to set the TICKINT bit here, but can't `modify()`
        // because readying the CSR register will throw away evidence of
        // expiration if one occurred, so we re-write entire value instead.
        SYSTICK_BASE.syst_csr.write(
            ControlAndStatus::TICKINT::CLEAR + ControlAndStatus::ENABLE::SET + Self::CLOCK_SOURCE,
        );
    }

    fn get_remaining_us(&self) -> Option<NonZeroU32> {
        let tics = SYSTICK_BASE.syst_cvr.read(CurrentValue::CURRENT);
        if SYSTICK_BASE.syst_csr.is_set(ControlAndStatus::COUNTFLAG) {
            None
        } else {
            NonZeroU32::new(self.frequency.tics_to_us(tics))
        }
    }
}
