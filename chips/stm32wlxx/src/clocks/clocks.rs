// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! High-level API for configuring the system clock (SYSCLK).
//! This abstracts the Rcc registers to safely switch between clocks and select
//! the SYSCLK source.

use kernel::ErrorCode;

use crate::chip_specific::ChipSpecs as ChipSpecsTrait;
use crate::clocks::{hse, hsi, msi, pll};
use crate::flash::Flash;
use crate::rcc::Rcc;
use crate::rcc::mco::{MCODivider, MCOSource};
use crate::rcc::oscillator::MsiRange;
use crate::rcc::pll::PllSource;
use crate::rcc::prescaler::{AHBPrescaler, APBPrescaler};
use crate::rcc::system_clock::SysClockSource;

// Number of register reads before giving up on a hardware acknowledgement
const TIMEOUT: usize = 1000;

fn wait_for(condition: impl Fn() -> bool) -> Result<(), ErrorCode> {
    for _ in 0..TIMEOUT {
        if condition() {
            return Ok(());
        }
    }
    Err(ErrorCode::BUSY)
}

/// Main struct for configuring on-board clocks.
pub struct Clocks<'a, ChipSpecs> {
    rcc: &'a Rcc,
    flash: Flash<ChipSpecs>,
    /// High speed internal clock
    pub hsi: hsi::Hsi<'a>,
    /// High speed external clock
    pub hse: hse::Hse<'a>,
    /// Multi-speed internal clock
    pub msi: msi::Msi<'a>,
    /// Main phase loop-lock clock
    pub pll: pll::Pll<'a, ChipSpecs>,
}

impl<'a, ChipSpecs: ChipSpecsTrait> Clocks<'a, ChipSpecs> {
    // The constructor must be called when the default peripherals are created
    pub fn new(rcc: &'a Rcc) -> Self {
        Self::new_with_flash(rcc, Flash::new())
    }

    pub(crate) fn new_with_flash(rcc: &'a Rcc, flash: Flash<ChipSpecs>) -> Self {
        Self {
            rcc,
            flash,
            hsi: hsi::Hsi::new(rcc),
            hse: hse::Hse::new(rcc),
            msi: msi::Msi::new(rcc),
            pll: pll::Pll::new(rcc),
        }
    }

    // Frequency of SYSCLK if `source` is selected, None if the source is not
    // running.
    fn get_source_frequency_hz(&self, source: SysClockSource) -> Option<usize> {
        match source {
            SysClockSource::MSI => self.msi.get_frequency_hz(),
            SysClockSource::HSI16 => self.hsi.get_frequency_mhz().map(|f| f * 1_000_000),
            SysClockSource::HSE32 => self.hse.get_sysclock_frequency_mhz().map(|f| f * 1_000_000),
            SysClockSource::PLLRCLK => self.pll.get_r_frequency_hz(),
        }
    }

    /// Set the system clock source.
    ///
    /// The number of flash wait states is adjusted to the new frequency.
    ///
    /// The peripherals which derive a rate from their clock (TIM2, USART and SPI)
    /// must be configured again after the frequency has changed.
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::FAIL]\) if the source is not enabled and ready.
    /// + [Err]\([ErrorCode::SIZE]\) if the frequency of the source is higher than the limits of
    ///   the system clock or of the buses.
    /// + [Err]\([ErrorCode::BUSY]\) if the switch took too long.
    pub fn set_sys_clock_source(&self, source: SysClockSource) -> Result<(), ErrorCode> {
        if source == self.get_sys_clock_source() {
            return Ok(());
        }

        let ready = match source {
            SysClockSource::MSI => self.rcc.is_msi_is_ready(),
            SysClockSource::HSI16 => self.rcc.is_hsi_is_ready(),
            SysClockSource::HSE32 => self.rcc.is_hse_is_ready(),
            SysClockSource::PLLRCLK => self.rcc.is_pll_ready(),
        };
        if !ready {
            return Err(ErrorCode::FAIL);
        }
        let new_frequency = self
            .get_source_frequency_hz(source)
            .ok_or(ErrorCode::FAIL)?;
        self.check_limits(new_frequency)?;

        self.change_sys_clock(new_frequency, || {
            self.rcc.set_sys_clock_source(source);
            wait_for(|| self.get_sys_clock_source() == source)
        })
    }

    /// Set the MSI frequency.
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::FAIL]\) if MSI is the source of the PLL and the PLL is enabled.
    /// + [Err]\([ErrorCode::SIZE]\) if MSI is the system clock and the frequency is higher than the
    ///   limits of the system clock or of the buses.
    /// + [Err]\([ErrorCode::BUSY]\) if MSI is not ready.
    pub fn set_msi_frequency(&self, range: MsiRange) -> Result<(), ErrorCode> {
        if self.rcc.is_pll_clock_enabled()
            && self.rcc.get_pll_clocks_source() == Some(PllSource::MSI)
        {
            return Err(ErrorCode::FAIL);
        }
        if self.rcc.is_msi_enabled() {
            // The range must not be modified if MSI is on but not ready
            wait_for(|| self.rcc.is_msi_is_ready())?;
        }

        let set_range = || {
            self.rcc.set_msi_frequency(range);
            if self.rcc.is_msi_enabled() {
                wait_for(|| self.rcc.is_msi_is_ready())
            } else {
                Ok(())
            }
        };

        if self.get_sys_clock_source() == SysClockSource::MSI {
            let new_frequency = range.frequency_hz() as usize;
            self.check_limits(new_frequency)?;
            self.change_sys_clock(new_frequency, set_range)
        } else {
            set_range()
        }
    }

    // Check the frequency of SYSCLK, and of the buses with the current
    // prescalers.
    fn check_limits(&self, sys_clock_hz: usize) -> Result<(), ErrorCode> {
        let hclk1 = sys_clock_hz / self.rcc.get_ahb_prescaler().divisor();
        let hclk3 = sys_clock_hz / self.rcc.get_shared_prescaler().divisor();
        if sys_clock_hz > ChipSpecs::SYS_CLOCK_FREQUENCY_LIMIT_MHZ * 1_000_000
            || hclk1 / self.rcc.get_apb1_prescaler().divisor()
                > ChipSpecs::APB1_FREQUENCY_LIMIT_MHZ * 1_000_000
            || hclk1 / self.rcc.get_apb2_prescaler().divisor()
                > ChipSpecs::APB2_FREQUENCY_LIMIT_MHZ * 1_000_000
            || hclk3 > ChipSpecs::APB3_FREQUENCY_LIMIT_MHZ * 1_000_000
        {
            return Err(ErrorCode::SIZE);
        }
        Ok(())
    }

    // Change SYSCLK with `change`, following the sequences of section 4.3.4 of
    // RM0453: more wait states are set before increasing the frequency, fewer
    // after decreasing it.
    fn change_sys_clock(
        &self,
        new_sys_clock_hz: usize,
        change: impl FnOnce() -> Result<(), ErrorCode>,
    ) -> Result<(), ErrorCode> {
        let old_flash_clock = self.get_shared_ahb_frequency_hz();
        let new_flash_clock = new_sys_clock_hz / self.rcc.get_shared_prescaler().divisor();

        if new_flash_clock > old_flash_clock {
            self.flash.set_latency_for_frequency(new_flash_clock)?;
        }
        change()?;
        if new_flash_clock < old_flash_clock {
            self.flash.set_latency_for_frequency(new_flash_clock)?;
        }
        Ok(())
    }

    /// Get the current system clock source
    pub fn get_sys_clock_source(&self) -> SysClockSource {
        self.rcc.get_sys_clock_source()
    }

    /// Get the current system clock frequency in Hz
    pub fn get_sys_clock_frequency_hz(&self) -> usize {
        // This unwrap can't panic because the hardware does not allow the
        // source of the system clock to be disabled.
        self.get_source_frequency_hz(self.get_sys_clock_source())
            .unwrap()
    }

    /// Get the current system clock frequency in MHz (rounded down)
    pub fn get_sys_clock_frequency_mhz(&self) -> usize {
        self.get_sys_clock_frequency_hz() / 1_000_000
    }

    /// Set the AHB prescaler (HCLK1, for CPU1, AHB1 and AHB2)
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::SIZE]\) if the APB1 or APB2 limits would be exceeded.
    /// + [Err]\([ErrorCode::BUSY]\) if the change took too long.
    pub fn set_ahb_prescaler(&self, prescaler: AHBPrescaler) -> Result<(), ErrorCode> {
        let ahb_frequency = self.get_sys_clock_frequency_hz() / prescaler.divisor();
        if ahb_frequency / self.rcc.get_apb1_prescaler().divisor()
            > ChipSpecs::APB1_FREQUENCY_LIMIT_MHZ * 1_000_000
            || ahb_frequency / self.rcc.get_apb2_prescaler().divisor()
                > ChipSpecs::APB2_FREQUENCY_LIMIT_MHZ * 1_000_000
        {
            return Err(ErrorCode::SIZE);
        }

        self.rcc.set_ahb_prescaler(prescaler);
        wait_for(|| self.rcc.is_ahb_prescaler_applied())
    }

    /// Get the current configured AHB prescaler
    pub fn get_ahb_prescaler(&self) -> AHBPrescaler {
        self.rcc.get_ahb_prescaler()
    }

    /// Get the frequency of the AHB (HCLK1) in MHz (rounded down)
    pub fn get_ahb_frequency_mhz(&self) -> usize {
        self.get_ahb_frequency() / 1_000_000
    }

    /// Set the APB1 prescaler
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::SIZE]\) if the APB1 limit would be exceeded.
    /// + [Err]\([ErrorCode::BUSY]\) if the change took too long.
    pub fn set_apb1_prescaler(&self, prescaler: APBPrescaler) -> Result<(), ErrorCode> {
        if self.get_ahb_frequency() / prescaler.divisor()
            > ChipSpecs::APB1_FREQUENCY_LIMIT_MHZ * 1_000_000
        {
            return Err(ErrorCode::SIZE);
        }
        self.rcc.set_apb1_prescaler(prescaler);
        wait_for(|| self.rcc.is_apb1_prescaler_applied())
    }

    /// Set the APB2 prescaler
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::SIZE]\) if the APB2 limit would be exceeded.
    /// + [Err]\([ErrorCode::BUSY]\) if the change took too long.
    pub fn set_apb2_prescaler(&self, prescaler: APBPrescaler) -> Result<(), ErrorCode> {
        if self.get_ahb_frequency() / prescaler.divisor()
            > ChipSpecs::APB2_FREQUENCY_LIMIT_MHZ * 1_000_000
        {
            return Err(ErrorCode::SIZE);
        }
        self.rcc.set_apb2_prescaler(prescaler);
        wait_for(|| self.rcc.is_apb2_prescaler_applied())
    }

    /// Set the clock source for the microcontroller clock output 1 (MCO1)
    ///
    /// The divider should be set first, with
    /// [set_mco1_clock_divider](Self::set_mco1_clock_divider).
    ///
    /// # Errors
    ///
    /// + [Err]\([ErrorCode::FAIL]\) if the source is HSE or PLLR and it is not enabled.
    pub fn set_mco1_clock_source(&self, source: MCOSource) -> Result<(), ErrorCode> {
        let enabled = match source {
            MCOSource::HSE => self.hse.is_enabled(),
            MCOSource::PLLR => self.pll.is_enabled(),
            _ => true,
        };
        if !enabled {
            return Err(ErrorCode::FAIL);
        }

        self.rcc.set_mco1_clock_source(source);

        Ok(())
    }

    /// Get the clock source of MCO1
    pub fn get_mco1_clock_source(&self) -> MCOSource {
        self.rcc.get_mco1_clock_source()
    }

    /// Set the MCO1 divider
    ///
    /// It is highly recommended to change it before the output is enabled
    /// (RM0453, description of RCC_CFGR).
    pub fn set_mco1_clock_divider(&self, divider: MCODivider) {
        self.rcc.set_mco_clock_divider(divider);
    }

    /// Get the MCO1 divider
    pub fn get_mco1_clock_divider(&self) -> MCODivider {
        self.rcc.get_mco_clock_divider()
    }

    /// Reset the sub-GHz radio
    pub fn reset_sub_radio(&self) {
        self.rcc.reset_sub_radio();
    }
}

/// Stm32wlxxClocks trait
///
/// This can be used to control clocks without the need to keep a reference of
/// the chip specific Clocks struct, for instance by peripherals.
pub trait Stm32wlxxClocks {
    /// Get RCC instance
    fn get_rcc(&self) -> &Rcc;

    /// Get current AHB clock (HCLK1) frequency in Hz
    fn get_ahb_frequency(&self) -> usize;

    /// Get current shared AHB clock (HCLK3, for AHB3, APB3 and the flash)
    /// frequency in Hz
    fn get_shared_ahb_frequency_hz(&self) -> usize;
}

impl<'a, ChipSpecs: ChipSpecsTrait> Stm32wlxxClocks for Clocks<'a, ChipSpecs> {
    fn get_rcc(&self) -> &'a Rcc {
        self.rcc
    }

    fn get_ahb_frequency(&self) -> usize {
        self.get_sys_clock_frequency_hz() / self.rcc.get_ahb_prescaler().divisor()
    }

    fn get_shared_ahb_frequency_hz(&self) -> usize {
        self.get_sys_clock_frequency_hz() / self.rcc.get_shared_prescaler().divisor()
    }
}
