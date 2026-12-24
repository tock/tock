// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use crate::rcc::pll::PllSource;
use crate::rcc::registers::{CFGR, PLLCFGR, Rcc};
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

impl Rcc {
    //*******************************************************************//
    //                          System Clock Methods                     //
    //*******************************************************************//

    // NOTE: The flash latency also needs to be configured when changing the system clock frequency
    // The new source must be enabled and ready.
    pub(crate) fn set_sys_clock_source(&self, sys_clock_source: SysClockSource) {
        self.registers()
            .cfgr
            .modify(CFGR::SW.val(sys_clock_source as u32));
    }

    // Get the current system clock source
    pub(crate) fn get_sys_clock_source(&self) -> SysClockSource {
        match self.registers().cfgr.read(CFGR::SWS) {
            0b00 => SysClockSource::MSI,
            0b01 => SysClockSource::HSI16,
            0b10 => SysClockSource::HSE32,
            _ => SysClockSource::PLLRCLK,
        }
    }

    pub(crate) fn is_msi_clock_system_clock(&self) -> bool {
        let system_clock_source = self.get_sys_clock_source();
        system_clock_source == SysClockSource::MSI
            || system_clock_source == SysClockSource::PLLRCLK
                && self.registers().pllcfgr.read(PLLCFGR::PLLSRC) == PllSource::MSI as u32
    }

    pub(crate) fn is_hsi_clock_system_clock(&self) -> bool {
        let system_clock_source = self.get_sys_clock_source();
        system_clock_source == SysClockSource::HSI16
            || system_clock_source == SysClockSource::PLLRCLK
                && self.registers().pllcfgr.read(PLLCFGR::PLLSRC) == PllSource::HSI16 as u32
    }

    pub(crate) fn is_hse_clock_system_clock(&self) -> bool {
        let system_clock_source = self.get_sys_clock_source();
        system_clock_source == SysClockSource::HSE32
            || system_clock_source == SysClockSource::PLLRCLK
                && self.registers().pllcfgr.read(PLLCFGR::PLLSRC) == PllSource::HSE32 as u32
    }
}

/// Clock sources for the CPU
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SysClockSource {
    MSI = 0b00,
    HSI16 = 0b01,
    HSE32 = 0b10,
    PLLRCLK = 0b11,
}
