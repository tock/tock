// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use crate::rcc::registers::{CFGR, Rcc};
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

impl Rcc {
    pub(crate) fn set_mco1_clock_source(&self, source: MCOSource) {
        self.registers()
            .cfgr
            .modify(CFGR::MCOSEL.val(source as u32));
    }

    pub(crate) fn get_mco1_clock_source(&self) -> MCOSource {
        match self.registers().cfgr.read(CFGR::MCOSEL) {
            0b0000 => MCOSource::DISABLED,
            0b0001 => MCOSource::SYSCLK,
            0b0010 => MCOSource::MSI,
            0b0011 => MCOSource::HSI,
            0b0100 => MCOSource::HSE,
            0b0101 => MCOSource::PLLR,
            0b0110 => MCOSource::LSI,
            0b1000 => MCOSource::LSE,
            0b1101 => MCOSource::PLLPCLK,
            0b1110 => MCOSource::PLLQCLK,
            _ => unreachable!(),
        }
    }

    pub(crate) fn set_mco_clock_divider(&self, divider: MCODivider) {
        self.registers()
            .cfgr
            .modify(CFGR::MCOPRE.val(divider as u32));
    }

    pub(crate) fn get_mco_clock_divider(&self) -> MCODivider {
        match self.registers().cfgr.read(CFGR::MCOPRE) {
            0b000 => MCODivider::DivideBy1,
            0b001 => MCODivider::DivideBy2,
            0b010 => MCODivider::DivideBy4,
            0b011 => MCODivider::DivideBy8,
            0b100 => MCODivider::DivideBy16,
            _ => unreachable!(),
        }
    }
}

/// Clock sources for the microcontroller clock output (MCO)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MCOSource {
    DISABLED = 0b0000,
    SYSCLK = 0b0001,
    MSI = 0b0010,
    HSI = 0b0011,
    HSE = 0b0100,
    PLLR = 0b0101,
    LSI = 0b0110,
    LSE = 0b1000,
    PLLPCLK = 0b1101,
    PLLQCLK = 0b1110,
}

/// Dividers for the microcontroller clock output (MCO)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MCODivider {
    DivideBy1 = 0b000,
    DivideBy2 = 0b001,
    DivideBy4 = 0b010,
    DivideBy8 = 0b011,
    DivideBy16 = 0b100,
}
