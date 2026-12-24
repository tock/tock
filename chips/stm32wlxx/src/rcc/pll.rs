// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use crate::rcc::registers::{CR, PLLCFGR, Rcc};
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

/// Division factors and multiplier of the PLL.
///
/// These are the actual factors, not the values of the register fields. The
/// outputs which are `None` are not used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PllConfig {
    /// Input divider, from 1 to 8
    pub m: u8,
    /// VCO multiplier, from 6 to 127
    pub n: u8,
    /// PLLPCLK divider, from 2 to 32
    pub p: Option<u8>,
    /// PLLQCLK divider, from 2 to 8
    pub q: Option<u8>,
    /// PLLRCLK divider, from 2 to 8
    pub r: Option<u8>,
}

impl Rcc {
    // This method must be called only when the PLL is disabled. All the outputs
    // are disabled, use `enable_pll_outputs()` once the PLL is ready.
    //
    // The M, P, Q and R fields contain the division factor minus one.
    pub(crate) fn configure_pll(&self, source: PllSource, config: &PllConfig) {
        let registers = self.registers();
        registers.pllcfgr.modify(
            PLLCFGR::PLLSRC.val(source as u32)
                + PLLCFGR::PLLM.val(u32::from(config.m) - 1)
                + PLLCFGR::PLLN.val(u32::from(config.n))
                + PLLCFGR::PLLPEN::CLEAR
                + PLLCFGR::PLLQEN::CLEAR
                + PLLCFGR::PLLREN::CLEAR,
        );
        if let Some(p) = config.p {
            registers
                .pllcfgr
                .modify(PLLCFGR::PLLP.val(u32::from(p) - 1));
        }
        if let Some(q) = config.q {
            registers
                .pllcfgr
                .modify(PLLCFGR::PLLQ.val(u32::from(q) - 1));
        }
        if let Some(r) = config.r {
            registers
                .pllcfgr
                .modify(PLLCFGR::PLLR.val(u32::from(r) - 1));
        }
    }

    pub(crate) fn enable_pll_outputs(&self, enable_p: bool, enable_q: bool, enable_r: bool) {
        self.registers().pllcfgr.modify(
            PLLCFGR::PLLPEN.val(u32::from(enable_p))
                + PLLCFGR::PLLQEN.val(u32::from(enable_q))
                + PLLCFGR::PLLREN.val(u32::from(enable_r)),
        );
    }

    /// Read the current configuration. The outputs which are disabled are `None`.
    pub(crate) fn get_pll_config(&self) -> PllConfig {
        let pllcfgr = self.registers().pllcfgr.extract();
        let divider = |enabled: bool, value: u32| enabled.then_some(value as u8 + 1);
        PllConfig {
            m: pllcfgr.read(PLLCFGR::PLLM) as u8 + 1,
            n: pllcfgr.read(PLLCFGR::PLLN) as u8,
            p: divider(pllcfgr.is_set(PLLCFGR::PLLPEN), pllcfgr.read(PLLCFGR::PLLP)),
            q: divider(pllcfgr.is_set(PLLCFGR::PLLQEN), pllcfgr.read(PLLCFGR::PLLQ)),
            r: divider(pllcfgr.is_set(PLLCFGR::PLLREN), pllcfgr.read(PLLCFGR::PLLR)),
        }
    }

    /// Get the clock source, or `None` if no clock is sent to the PLL.
    pub(crate) fn get_pll_clocks_source(&self) -> Option<PllSource> {
        match self.registers().pllcfgr.read(PLLCFGR::PLLSRC) {
            0b01 => Some(PllSource::MSI),
            0b10 => Some(PllSource::HSI16),
            0b11 => Some(PllSource::HSE32),
            _ => None,
        }
    }

    pub(crate) fn set_pll_enable(&self, enable: bool) {
        self.registers().cr.modify(CR::PLLON.val(u32::from(enable)));
    }

    pub(crate) fn is_pll_clock_enabled(&self) -> bool {
        self.registers().cr.is_set(CR::PLLON)
    }

    pub(crate) fn is_pll_ready(&self) -> bool {
        self.registers().cr.is_set(CR::PLLRDY)
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum PllSource {
    MSI = 0b01,
    HSI16 = 0b10,
    HSE32 = 0b11,
}
