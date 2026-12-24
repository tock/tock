// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! PLL clock driver for the STM32WL5x family (RM0453, section 7.2.4).
//!
//! The Cortex-M4 of the STM32WL5x has no FPU, so all the computations use
//! integers.

use core::marker::PhantomData;
use core::ops::RangeInclusive;

use crate::chip_specific::clock_constants;
use crate::clocks::hse::HSE_FREQUENCY_MHZ;
use crate::clocks::hsi::HSI_FREQUENCY_MHZ;
use crate::rcc::Rcc;
use crate::rcc::pll::{PllConfig, PllSource};
use crate::rcc::system_clock::SysClockSource;

/// Main PLL clock structure.
pub struct Pll<'a, PllConstants> {
    rcc: &'a Rcc,
    _marker: PhantomData<PllConstants>,
}

/// Desired frequencies in MHz of the PLL outputs. The outputs which are `None`
/// are disabled.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PllTargets {
    /// PLLPCLK, for the ADC
    pub p_mhz: Option<u32>,
    /// PLLQCLK, for the RNG and I2S
    pub q_mhz: Option<u32>,
    /// PLLRCLK, for the system clock
    pub r_mhz: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PllError {
    /// No configuration gives the desired frequencies within the constraints
    NoSolution,
    /// The source clock is not running
    InvalidSource,
    /// The PLL can't be modified because it is the system clock
    InUse,
    /// The PLL did not lock or unlock in time
    Timeout,
}

impl<'a, PllConstants: clock_constants::PllConstants> Pll<'a, PllConstants> {
    pub(in crate::clocks) fn new(rcc: &'a Rcc) -> Self {
        Self {
            rcc,
            _marker: PhantomData,
        }
    }

    /// Configure and start the PLL.
    ///
    /// The source must already be running. `max_ppm_error` is the maximum
    /// relative error allowed on each output (10_000 is 1%).
    ///
    /// Use [Clocks::set_sys_clock_source](crate::clocks::Clocks::set_sys_clock_source) to select
    /// the R output as the system clock.
    pub fn configure(
        &self,
        source: PllSource,
        targets: PllTargets,
        max_ppm_error: u32,
    ) -> Result<(), PllError> {
        if self.rcc.get_sys_clock_source() == SysClockSource::PLLRCLK {
            return Err(PllError::InUse);
        }
        let ready = match source {
            PllSource::MSI => self.rcc.is_msi_is_ready(),
            PllSource::HSI16 => self.rcc.is_hsi_is_ready(),
            PllSource::HSE32 => self.rcc.is_hse_is_ready(),
        };
        if !ready {
            return Err(PllError::InvalidSource);
        }
        let config = Self::solve(self.source_frequency_hz(source), targets, max_ppm_error)
            .ok_or(PllError::NoSolution)?;

        // The PLL configuration can only be written when the PLL is disabled
        self.disable()?;
        self.rcc.configure_pll(source, &config);
        self.rcc.set_pll_enable(true);
        self.wait_ready(true)?;
        self.rcc
            .enable_pll_outputs(config.p.is_some(), config.q.is_some(), config.r.is_some());
        Ok(())
    }

    /// Stop the PLL.
    pub fn disable(&self) -> Result<(), PllError> {
        if self.rcc.get_sys_clock_source() == SysClockSource::PLLRCLK {
            return Err(PllError::InUse);
        }
        self.rcc.set_pll_enable(false);
        self.wait_ready(false)
    }

    /// Check whether the PLL is enabled or not.
    pub fn is_enabled(&self) -> bool {
        self.rcc.is_pll_clock_enabled()
    }

    /// Get the frequency in Hz of PLLPCLK, or `None` if it is disabled.
    pub fn get_p_frequency_hz(&self) -> Option<usize> {
        self.output_frequency_hz(|config| config.p)
    }

    /// Get the frequency in Hz of PLLQCLK, or `None` if it is disabled.
    pub fn get_q_frequency_hz(&self) -> Option<usize> {
        self.output_frequency_hz(|config| config.q)
    }

    /// Get the frequency in Hz of PLLRCLK, or `None` if it is disabled.
    pub fn get_r_frequency_hz(&self) -> Option<usize> {
        self.output_frequency_hz(|config| config.r)
    }

    fn output_frequency_hz(&self, divider: impl FnOnce(&PllConfig) -> Option<u8>) -> Option<usize> {
        if !self.is_enabled() {
            return None;
        }
        let source = self.rcc.get_pll_clocks_source()?;
        let config = self.rcc.get_pll_config();
        let divider = divider(&config)?;
        let vco = Self::vco_frequency_hz(self.source_frequency_hz(source), config.m, config.n);
        Some((vco / u64::from(divider)) as usize)
    }

    fn wait_ready(&self, ready: bool) -> Result<(), PllError> {
        // The lock time is at most 40 us
        for _ in 0..10_000 {
            if self.rcc.is_pll_ready() == ready {
                return Ok(());
            }
        }
        Err(PllError::Timeout)
    }

    fn source_frequency_hz(&self, source: PllSource) -> u32 {
        match source {
            PllSource::HSI16 => HSI_FREQUENCY_MHZ as u32 * 1_000_000,
            PllSource::HSE32 => HSE_FREQUENCY_MHZ as u32 * 1_000_000,
            PllSource::MSI => self.rcc.get_msi_frequency().frequency_hz(),
        }
    }

    fn vco_frequency_hz(source_hz: u32, m: u8, n: u8) -> u64 {
        u64::from(source_hz) * u64::from(n) / u64::from(m)
    }

    /// Find the configuration with the smallest total error. The lowest VCO
    /// frequency is preferred, because it reduces the power consumption.
    fn solve(source_hz: u32, targets: PllTargets, max_ppm_error: u32) -> Option<PllConfig> {
        let mut best: Option<(u64, u64, PllConfig)> = None;

        for m in PllConstants::PLL_M_RANGE {
            let vco_in = source_hz / u32::from(m);
            if vco_in < PllConstants::PLL_VCO_IN_MIN_HZ || vco_in > PllConstants::PLL_VCO_IN_MAX_HZ
            {
                continue;
            }

            for n in PllConstants::PLL_N_RANGE {
                let vco = Self::vco_frequency_hz(source_hz, m, n);
                if vco < u64::from(PllConstants::PLL_VCO_OUT_MIN_HZ)
                    || vco > u64::from(PllConstants::PLL_VCO_OUT_MAX_HZ)
                {
                    continue;
                }

                // The outputs are independent once the VCO frequency is set
                let p = Self::solve_output(
                    vco,
                    targets.p_mhz,
                    PllConstants::PLL_P_RANGE,
                    PllConstants::PLL_P_MIN_HZ,
                    max_ppm_error,
                );
                let q = Self::solve_output(
                    vco,
                    targets.q_mhz,
                    PllConstants::PLL_Q_RANGE,
                    PllConstants::PLL_QR_MIN_HZ,
                    max_ppm_error,
                );
                let r = Self::solve_output(
                    vco,
                    targets.r_mhz,
                    PllConstants::PLL_R_RANGE,
                    PllConstants::PLL_QR_MIN_HZ,
                    max_ppm_error,
                );
                let (Some((p, p_error)), Some((q, q_error)), Some((r, r_error))) = (p, q, r) else {
                    continue;
                };

                let error = p_error + q_error + r_error;
                if best
                    .is_none_or(|(best_error, best_vco, _)| (error, vco) < (best_error, best_vco))
                {
                    best = Some((error, vco, PllConfig { m, n, p, q, r }));
                }
            }
        }

        best.map(|(_, _, config)| config)
    }

    /// Find the best divider of an output. Returns the divider and its error in
    /// ppm, or `None` if the target can't be reached.
    fn solve_output(
        vco: u64,
        target_mhz: Option<u32>,
        range: RangeInclusive<u8>,
        min_hz: u32,
        max_ppm_error: u32,
    ) -> Option<(Option<u8>, u64)> {
        let Some(target_mhz) = target_mhz else {
            // The output is not used
            return Some((None, 0));
        };
        let target = u64::from(target_mhz) * 1_000_000;
        if target < u64::from(min_hz) || target > u64::from(PllConstants::PLL_OUT_MAX_HZ) {
            return None;
        }

        // The best divider is one of the two integers around the exact ratio
        let ratio = vco / target;
        [ratio, ratio + 1]
            .into_iter()
            .filter_map(|divider| {
                let divider = u8::try_from(divider).ok()?;
                if !range.contains(&divider) {
                    return None;
                }
                let divisor = u64::from(divider);
                // Compare without rounding the output frequency
                if vco > u64::from(PllConstants::PLL_OUT_MAX_HZ) * divisor
                    || vco < u64::from(min_hz) * divisor
                {
                    return None;
                }
                let error = vco.abs_diff(target * divisor) * 1_000_000 / (target * divisor);
                (error <= u64::from(max_ppm_error)).then_some((Some(divider), error))
            })
            .min_by_key(|&(_, error)| error)
    }
}
