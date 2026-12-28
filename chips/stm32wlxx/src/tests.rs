// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Host tests. The registers are replaced by regular memory, so the bits set by
//! the hardware have to be written by the tests.

extern crate std;
use std::boxed::Box;

use kernel::ErrorCode;
use kernel::platform::chip::ClockInterface;
use kernel::utilities::StaticRef;

use crate::chip_specific::clock_constants::{PllConstants, SystemClockConstants};
use crate::chip_specific::flash::{FlashChipSpecific, FlashLatency3};
use crate::clocks::phclk::{PCLK1, PCLK2, PCLK3, PeripheralClock, PeripheralClockType};
use crate::clocks::pll::{PllError, PllTargets};
use crate::clocks::{Clocks, Stm32wlxxClocks};
use crate::flash::Flash;
use crate::rcc::Rcc;
use crate::rcc::mco::{MCODivider, MCOSource};
use crate::rcc::oscillator::MsiRange;
use crate::rcc::pll::PllSource;
use crate::rcc::prescaler::{AHBPrescaler, APBPrescaler};
use crate::rcc::registers::RccRegisters;
use crate::rcc::system_clock::SysClockSource;

const CR: usize = 0x00;
const CFGR: usize = 0x08;
const PLLCFGR: usize = 0x0C;
const APB1ENR1: usize = 0x58;
const APB2ENR: usize = 0x60;
const APB3ENR: usize = 0x64;
const CCIPR: usize = 0x88;
const CSR: usize = 0x94;
const EXTCFGR: usize = 0x108;

const HSIRDY: u32 = 1 << 10;
const HSERDY: u32 = 1 << 17;
const PLLRDY: u32 = 1 << 25;

enum TestSpecs {}

impl PllConstants for TestSpecs {}

impl SystemClockConstants for TestSpecs {
    const APB1_FREQUENCY_LIMIT_MHZ: usize = 48;
    const APB2_FREQUENCY_LIMIT_MHZ: usize = 48;
    const APB3_FREQUENCY_LIMIT_MHZ: usize = 48;
    const SYS_CLOCK_FREQUENCY_LIMIT_MHZ: usize = 48;
}

impl FlashChipSpecific for TestSpecs {
    type FlashLatency = FlashLatency3;

    // Table 12 of RM0453, VCORE range 1
    fn get_number_wait_cycles_based_on_frequency(frequency_mhz: usize) -> FlashLatency3 {
        match frequency_mhz {
            0..=18 => FlashLatency3::Latency0,
            19..=36 => FlashLatency3::Latency1,
            _ => FlashLatency3::Latency2,
        }
    }
}

struct Hardware {
    rcc: *mut u32,
    flash: *mut u32,
    clocks: Clocks<'static, TestSpecs>,
}

impl Hardware {
    /// State after a reset, according to RM0453.
    fn new() -> Self {
        let rcc = Box::leak(Box::new([0u32; size_of::<RccRegisters>() / 4])).as_mut_ptr();
        let flash = Box::into_raw(Box::new(0x600u32));
        // SAFETY: the memory is leaked, aligned, and has the size of the registers.
        let (rcc_registers, flash_registers) =
            unsafe { (StaticRef::new(rcc.cast()), StaticRef::new(flash.cast())) };
        let hardware = Self {
            rcc,
            flash,
            clocks: Clocks::new_with_flash(
                Box::leak(Box::new(Rcc::new_for_test(rcc_registers))),
                Flash::new_for_test(flash_registers),
            ),
        };
        hardware.write(CR, 0x63);
        hardware.write(CFGR, 0x0007_0000);
        hardware.write(PLLCFGR, 0x2204_0100);
        hardware.write(CSR, 0x0C01_C600);
        hardware.write(EXTCFGR, 0x0003_0000);
        hardware
    }

    fn read(&self, offset: usize) -> u32 {
        assert!(offset < size_of::<RccRegisters>());
        // SAFETY: the offset is in bounds.
        unsafe { self.rcc.byte_add(offset).read_volatile() }
    }

    fn write(&self, offset: usize, value: u32) {
        assert!(offset < size_of::<RccRegisters>());
        // SAFETY: the offset is in bounds.
        unsafe { self.rcc.byte_add(offset).write_volatile(value) }
    }

    fn set_bits(&self, offset: usize, bits: u32) {
        self.write(offset, self.read(offset) | bits);
    }

    /// Acknowledge the system clock switch: copy CFGR.SW to CFGR.SWS.
    fn switch_sys_clock(&self) {
        let cfgr = self.read(CFGR);
        self.write(CFGR, cfgr & !0b1100 | (cfgr & 0b11) << 2);
    }

    fn flash_latency(&self) -> u32 {
        // SAFETY: the memory is leaked.
        unsafe { self.flash.read_volatile() & 0b111 }
    }

    fn clock(&self, clock: PeripheralClockType) -> PeripheralClock<'_> {
        PeripheralClock::new(clock, &self.clocks)
    }
}

#[test]
fn msi_is_the_clock_after_reset() {
    let hw = Hardware::new();
    assert_eq!(SysClockSource::MSI, hw.clocks.get_sys_clock_source());
    assert_eq!(4_000_000, hw.clocks.get_sys_clock_frequency_hz());
    assert_eq!(4_000_000, hw.clocks.get_ahb_frequency());
}

#[test]
fn msi_range_depends_on_msirgsel() {
    let hw = Hardware::new();
    // MSIRANGE is 48 MHz, but CSR.MSISRANGE (4 MHz) is used until MSIRGSEL is set
    hw.write(CR, 0b1011 << 4 | 0b11);
    assert_eq!(Some(4), hw.clocks.msi.get_frequency_mhz());

    assert_eq!(Ok(()), hw.clocks.set_msi_frequency(MsiRange::Range48MHz));
    assert_eq!(48_000_000, hw.clocks.get_sys_clock_frequency_hz());
    assert_eq!(2, hw.flash_latency());

    assert_eq!(Ok(()), hw.clocks.set_msi_frequency(MsiRange::Range100kHz));
    assert_eq!(100_000, hw.clocks.get_sys_clock_frequency_hz());
    assert_eq!(0, hw.flash_latency());
}

#[test]
fn hse_as_system_clock() {
    let hw = Hardware::new();
    assert_eq!(
        Err(ErrorCode::FAIL),
        hw.clocks.set_sys_clock_source(SysClockSource::HSE32)
    );

    hw.set_bits(CR, 1 << 16 | HSERDY);
    // The hardware never acknowledges the switch
    assert_eq!(
        Err(ErrorCode::BUSY),
        hw.clocks.set_sys_clock_source(SysClockSource::HSE32)
    );
    // The wait states are set before the switch
    assert_eq!(1, hw.flash_latency());
    hw.switch_sys_clock();
    assert_eq!(32_000_000, hw.clocks.get_sys_clock_frequency_hz());

    // HSEPRE
    hw.set_bits(CR, 1 << 20);
    assert_eq!(16_000_000, hw.clocks.get_sys_clock_frequency_hz());
}

#[test]
fn pll_at_48_mhz_from_hsi() {
    let hw = Hardware::new();
    let targets = PllTargets {
        r_mhz: Some(48),
        ..Default::default()
    };
    assert_eq!(
        Err(PllError::InvalidSource),
        hw.clocks.pll.configure(PllSource::HSI16, targets, 0)
    );

    hw.set_bits(CR, 1 << 8 | HSIRDY);
    // The PLL never locks, but it is configured
    assert_eq!(
        Err(PllError::Timeout),
        hw.clocks.pll.configure(PllSource::HSI16, targets, 0)
    );
    // PLLSRC = HSI16, PLLM = 0 (/1), PLLN = 6, PLLR = 1 (/2): VCO at 96 MHz. The
    // other dividers keep their reset values.
    assert_eq!(0x2204_0602, hw.read(PLLCFGR));

    hw.set_bits(CR, PLLRDY);
    hw.set_bits(PLLCFGR, 1 << 28);
    assert_eq!(Some(48_000_000), hw.clocks.pll.get_r_frequency_hz());
    assert_eq!(None, hw.clocks.pll.get_p_frequency_hz());

    assert_eq!(
        Err(ErrorCode::BUSY),
        hw.clocks.set_sys_clock_source(SysClockSource::PLLRCLK)
    );
    assert_eq!(2, hw.flash_latency());
    hw.switch_sys_clock();
    assert_eq!(48_000_000, hw.clocks.get_sys_clock_frequency_hz());

    // The PLL and its source can't be modified any more
    assert_eq!(Err(PllError::InUse), hw.clocks.pll.disable());
    assert_eq!(Err(ErrorCode::FAIL), hw.clocks.hsi.disable());
}

#[test]
fn pll_targets_out_of_range() {
    let hw = Hardware::new();
    hw.set_bits(CR, 1 << 8 | HSIRDY);
    for targets in [
        PllTargets {
            p_mhz: Some(62),
            ..Default::default()
        },
        PllTargets {
            q_mhz: Some(60),
            ..Default::default()
        },
        PllTargets {
            r_mhz: Some(11),
            ..Default::default()
        },
    ] {
        assert_eq!(
            Err(PllError::NoSolution),
            hw.clocks.pll.configure(PllSource::HSI16, targets, 1000)
        );
    }
}

#[test]
fn prescalers() {
    let hw = Hardware::new();
    assert_eq!(Ok(()), hw.clocks.set_ahb_prescaler(AHBPrescaler::Div2));
    assert_eq!(2_000_000, hw.clocks.get_ahb_frequency());
    assert_eq!(Ok(()), hw.clocks.set_apb1_prescaler(APBPrescaler::Div4));

    let frequency = |clock| hw.clock(clock).get_frequency();
    assert_eq!(500_000, frequency(PeripheralClockType::APB1(PCLK1::USART2)));
    // The timer clock is twice PCLK1
    assert_eq!(1_000_000, frequency(PeripheralClockType::APB1(PCLK1::TIM2)));
    assert_eq!(2_000_000, frequency(PeripheralClockType::APB2(PCLK2::TIM1)));
    // HCLK3 does not depend on the AHB prescaler
    assert_eq!(
        4_000_000,
        frequency(PeripheralClockType::APB3(PCLK3::SUBGHZSPI))
    );
}

#[test]
fn peripheral_clock_gates() {
    let hw = Hardware::new();
    for (clock, offset, bit) in [
        (PeripheralClockType::APB1(PCLK1::TIM2), APB1ENR1, 0),
        (PeripheralClockType::APB1(PCLK1::USART2), APB1ENR1, 17),
        (PeripheralClockType::APB1(PCLK1::I2C2), APB1ENR1, 22),
        (PeripheralClockType::APB2(PCLK2::SPI1), APB2ENR, 12),
        (PeripheralClockType::APB2(PCLK2::USART1), APB2ENR, 14),
        (PeripheralClockType::APB3(PCLK3::SUBGHZSPI), APB3ENR, 0),
    ] {
        let clock = hw.clock(clock);
        assert!(!clock.is_enabled());
        clock.enable();
        assert_eq!(1 << bit, hw.read(offset));
        assert!(clock.is_enabled());
        clock.disable();
        assert_eq!(0, hw.read(offset));
    }
}

#[test]
fn i2c_kernel_clock() {
    let hw = Hardware::new();
    hw.clock(PeripheralClockType::APB1(PCLK1::I2C3))
        .select_hsi16_kernel_clock();
    assert_eq!(0b10 << 16, hw.read(CCIPR));
    assert!(hw.clocks.hsi.is_enabled());
}

#[test]
fn mco1_output() {
    let hw = Hardware::new();
    assert_eq!(MCOSource::DISABLED, hw.clocks.get_mco1_clock_source());

    // The divider can be set while the output is disabled
    hw.clocks.set_mco1_clock_divider(MCODivider::DivideBy16);
    assert_eq!(MCODivider::DivideBy16, hw.clocks.get_mco1_clock_divider());
    assert_eq!(Ok(()), hw.clocks.set_mco1_clock_source(MCOSource::HSI));
    assert_eq!(MCOSource::HSI, hw.clocks.get_mco1_clock_source());
    // MCOPRE and MCOSEL are set, the rest of CFGR is unchanged
    assert_eq!(0x4307_0000, hw.read(CFGR));

    // HSE and the PLL must be enabled
    for (source, enable) in [(MCOSource::HSE, 1 << 16), (MCOSource::PLLR, 1 << 24)] {
        assert_eq!(
            Err(ErrorCode::FAIL),
            hw.clocks.set_mco1_clock_source(source)
        );
        hw.set_bits(CR, enable);
        assert_eq!(Ok(()), hw.clocks.set_mco1_clock_source(source));
        assert_eq!(source, hw.clocks.get_mco1_clock_source());
    }
}
