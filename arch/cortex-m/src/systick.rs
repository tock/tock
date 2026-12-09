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

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference tics -> us conversion in 64-bit arithmetic, rounding down
    /// and saturating at `u32::MAX`.
    fn ref_tics_to_us(tics: u32, hertz: u32) -> u32 {
        if hertz == 0 {
            return 0;
        }
        (tics as u64 * 1_000_000 / hertz as u64).min(u32::MAX as u64) as u32
    }

    /// Reference us -> tics conversion in 64-bit arithmetic, rounding down
    /// and saturating at `u32::MAX`.
    fn ref_us_to_tics(us: u32, hertz: u32) -> u32 {
        (us as u64 * hertz as u64 / 1_000_000).min(u32::MAX as u64) as u32
    }

    /// Tic counts to check: edge cases around the millisecond split and the
    /// 24-bit counter limit, plus a sweep across the whole counter range.
    fn tic_values(hertz: u32) -> impl Iterator<Item = u32> {
        let tics_per_ms = hertz / 1000;
        let edges = [
            0,
            1,
            2,
            999,
            1000,
            1001,
            tics_per_ms.saturating_sub(1),
            tics_per_ms,
            tics_per_ms.saturating_add(1),
            tics_per_ms.saturating_mul(10),
            tics_per_ms.saturating_mul(10).saturating_sub(1),
            MAX_RELOAD - 1,
            MAX_RELOAD,
        ];
        // 997 is prime, so the sweep hits a variety of remainders.
        edges
            .into_iter()
            .filter(|&t| t <= MAX_RELOAD)
            .chain((0..=MAX_RELOAD).step_by(997))
    }

    /// Microsecond values to check: edge cases around the millisecond split
    /// and typical timeslices, plus a sweep across the whole u32 range.
    fn us_values() -> impl Iterator<Item = u32> {
        let edges = [
            0,
            1,
            999,
            1000,
            1001,
            1999,
            10_000,
            100_000,
            1_000_000,
            u32::MAX - 1,
            u32::MAX,
        ];
        // 65_521 is prime, so the sweep hits a variety of remainders.
        edges.into_iter().chain((0..=u32::MAX).step_by(65_521))
    }

    /// Check a frequency source against the 64-bit reference conversions.
    fn check_against_reference<F: SysTickFrequency>(freq: &F) {
        let hertz = freq.hertz();
        for tics in tic_values(hertz) {
            assert_eq!(
                freq.tics_to_us(tics),
                ref_tics_to_us(tics, hertz),
                "tics_to_us({tics}) at {hertz} Hz"
            );
        }
        for us in us_values() {
            assert_eq!(
                freq.us_to_tics(us),
                ref_us_to_tics(us, hertz),
                "us_to_tics({us}) at {hertz} Hz"
            );
        }
    }

    // Frequencies used by in-tree boards, plus the smallest and largest
    // values `FixedHz` accepts.
    #[test]
    fn fixed_hz_matches_reference() {
        check_against_reference(&FixedHz::<1_000>);
        check_against_reference(&FixedHz::<32_000>);
        check_against_reference(&FixedHz::<1_000_000>);
        check_against_reference(&FixedHz::<4_000_000>);
        check_against_reference(&FixedHz::<8_000_000>);
        check_against_reference(&FixedHz::<12_000_000>);
        check_against_reference(&FixedHz::<16_000_000>);
        check_against_reference(&FixedHz::<25_000_000>);
        check_against_reference(&FixedHz::<48_000_000>);
        check_against_reference(&FixedHz::<64_000_000>);
        check_against_reference(&FixedHz::<125_000_000>);
        check_against_reference(&FixedHz::<792_000_000>);
        check_against_reference(&FixedHz::<4_294_967_000>);
    }

    #[test]
    fn fixed_hz_reports_hertz() {
        assert_eq!(FixedHz::<64_000_000>.hertz(), 64_000_000);
        assert_eq!(FixedHz::<64_000_000>::TICS_PER_MS, 64_000);
        assert_eq!(FixedHz::<1_000>::TICS_PER_MS, 1);
    }

    #[test]
    fn fixed_hz_known_values() {
        let f = FixedHz::<64_000_000>;
        assert_eq!(f.tics_to_us(64), 1);
        assert_eq!(f.tics_to_us(63), 0);
        assert_eq!(f.tics_to_us(64_000), 1000);
        assert_eq!(f.tics_to_us(640_000), 10_000);
        assert_eq!(f.us_to_tics(1), 64);
        assert_eq!(f.us_to_tics(10_000), 640_000);

        // 12 MHz: 12 tics per microsecond.
        let f = FixedHz::<12_000_000>;
        assert_eq!(f.tics_to_us(11), 0);
        assert_eq!(f.tics_to_us(12), 1);
        assert_eq!(f.tics_to_us(MAX_RELOAD), 1_398_101);
        assert_eq!(f.us_to_tics(1_398_101), 16_777_212);

        // 1 kHz: a full 24-bit counter is far longer than u32 microseconds.
        let f = FixedHz::<1_000>;
        assert_eq!(f.tics_to_us(1), 1000);
        assert_eq!(f.tics_to_us(MAX_RELOAD), u32::MAX);
        assert_eq!(f.us_to_tics(999), 0);
        assert_eq!(f.us_to_tics(1000), 1);
    }

    #[test]
    fn fixed_hz_us_to_tics_saturates() {
        // 4,294,967,295 us at 792 MHz is about 3.4e12 tics.
        assert_eq!(FixedHz::<792_000_000>.us_to_tics(u32::MAX), u32::MAX);
        assert_eq!(FixedHz::<4_294_967_000>.us_to_tics(u32::MAX), u32::MAX);
    }

    #[test]
    fn conversions_round_down_and_do_not_grow() {
        // Converting one way and back never returns more than we started
        // with, since both directions round down.
        let f = FixedHz::<48_000_000>;
        for tics in tic_values(f.hertz()) {
            assert!(f.us_to_tics(f.tics_to_us(tics)) <= tics, "tics {tics}");
        }
        for us in us_values() {
            let tics = f.us_to_tics(us);
            if tics <= MAX_RELOAD {
                assert!(f.tics_to_us(tics) <= us, "us {us}");
            }
        }
    }

    // Frequencies that are whole kHz take the 32-bit path; the rest take
    // the 64-bit fallback. Both must match the reference.
    #[test]
    fn dynamic_hz_matches_reference() {
        for hertz in [
            1,
            7,
            999,
            1_000,
            1_001,
            32_768,
            1_000_000,
            12_345_678,
            16_777_216,
            64_000_000,
            100_000_007,
            792_000_000,
            4_294_967_000,
            u32::MAX,
        ] {
            check_against_reference(&DynamicHz::new(hertz));
        }
    }

    #[test]
    fn dynamic_hz_zero_frequency() {
        // An unset frequency reports the timeslice as expired rather than
        // dividing by zero.
        let f = DynamicHz::new(0);
        assert_eq!(f.tics_to_us(0), 0);
        assert_eq!(f.tics_to_us(MAX_RELOAD), 0);
        assert_eq!(f.us_to_tics(0), 0);
        assert_eq!(f.us_to_tics(u32::MAX), 0);
    }

    struct TestFrequencyCapability;
    unsafe impl SysTickFrequencyCapability for TestFrequencyCapability {}

    #[test]
    fn dynamic_hz_set_hertz() {
        let systick: SysTick<DynamicHz> = SysTick::new_dynamic_frequency(1_000_000);
        assert_eq!(systick.frequency.hertz(), 1_000_000);
        assert_eq!(systick.frequency.tics_to_us(1000), 1000);

        systick.set_hertz(32_768, &TestFrequencyCapability);
        assert_eq!(systick.frequency.hertz(), 32_768);
        assert_eq!(systick.frequency.tics_to_us(32_768), 1_000_000);
        assert_eq!(systick.frequency.tics_to_us(1), 30);
        assert_eq!(systick.frequency.us_to_tics(1_000_000), 32_768);
    }

    #[test]
    fn whole_tics_per_ms_values() {
        assert_eq!(whole_tics_per_ms(0), None);
        assert_eq!(whole_tics_per_ms(999), None);
        assert_eq!(whole_tics_per_ms(1_000), Some(1));
        assert_eq!(whole_tics_per_ms(1_001), None);
        assert_eq!(whole_tics_per_ms(32_768), None);
        assert_eq!(whole_tics_per_ms(64_000_000), Some(64_000));
        assert_eq!(whole_tics_per_ms(4_294_967_000), Some(4_294_967));
        assert_eq!(whole_tics_per_ms(u32::MAX), None);
    }

    #[test]
    fn us_to_reload_clamps_to_24_bits() {
        let systick: SysTick<FixedHz<64_000_000>> = SysTick::new_fixed_frequency();
        assert_eq!(systick.us_to_reload(10_000), 640_000);
        // 262,143 us is the longest timeslice that fits at 64 MHz.
        assert_eq!(systick.us_to_reload(262_143), 16_777_152);
        assert_eq!(systick.us_to_reload(262_144), MAX_RELOAD);
        assert_eq!(systick.us_to_reload(1_000_000), MAX_RELOAD);
        assert_eq!(systick.us_to_reload(u32::MAX), MAX_RELOAD);

        let systick: SysTick<DynamicHz> = SysTick::new_dynamic_frequency(32_768);
        assert_eq!(systick.us_to_reload(1_000_000), 32_768);
        assert_eq!(systick.us_to_reload(u32::MAX), MAX_RELOAD);
    }
}
