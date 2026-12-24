// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use crate::rcc::registers::{CFGR, EXTCFGR, Rcc};
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

impl Rcc {
    // AHB prescaler (HCLK1: CPU1, AHB1 and AHB2)
    pub(crate) fn set_ahb_prescaler(&self, ahb_prescaler: AHBPrescaler) {
        self.registers()
            .cfgr
            .modify(CFGR::HPRE.val(ahb_prescaler as u32));
    }

    pub(crate) fn get_ahb_prescaler(&self) -> AHBPrescaler {
        AHBPrescaler::from_register(self.registers().cfgr.read(CFGR::HPRE))
    }

    pub(crate) fn is_ahb_prescaler_applied(&self) -> bool {
        self.registers().cfgr.is_set(CFGR::HPREF)
    }

    // Shared prescaler (HCLK3: AHB3, APB3, flash, SRAM1 and SRAM2)
    pub(crate) fn set_shared_prescaler(&self, prescaler: AHBPrescaler) {
        self.registers()
            .extcfgr
            .modify(EXTCFGR::SHDHPRE.val(prescaler as u32));
    }

    pub(crate) fn get_shared_prescaler(&self) -> AHBPrescaler {
        AHBPrescaler::from_register(self.registers().extcfgr.read(EXTCFGR::SHDHPRE))
    }

    pub(crate) fn is_shared_prescaler_applied(&self) -> bool {
        self.registers().extcfgr.is_set(EXTCFGR::SHDHPREF)
    }

    // APB1 prescaler
    pub(crate) fn set_apb1_prescaler(&self, apb1_prescaler: APBPrescaler) {
        self.registers()
            .cfgr
            .modify(CFGR::PPRE1.val(apb1_prescaler as u32));
    }

    pub(crate) fn get_apb1_prescaler(&self) -> APBPrescaler {
        APBPrescaler::from_register(self.registers().cfgr.read(CFGR::PPRE1))
    }

    pub(crate) fn is_apb1_prescaler_applied(&self) -> bool {
        self.registers().cfgr.is_set(CFGR::PPRE1F)
    }

    // APB2 prescaler
    pub(crate) fn set_apb2_prescaler(&self, apb2_prescaler: APBPrescaler) {
        self.registers()
            .cfgr
            .modify(CFGR::PPRE2.val(apb2_prescaler as u32));
    }

    pub(crate) fn get_apb2_prescaler(&self) -> APBPrescaler {
        APBPrescaler::from_register(self.registers().cfgr.read(CFGR::PPRE2))
    }

    pub(crate) fn is_apb2_prescaler_applied(&self) -> bool {
        self.registers().cfgr.is_set(CFGR::PPRE2F)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AHBPrescaler {
    Div1 = 0b0000, // SYSCLK not divided (default)
    Div3 = 0b0001, // SYSCLK divided by 3
    Div5 = 0b0010, // SYSCLK divided by 5
    // 0b0011 and 0b0100 reserved or not defined, treated as Div1
    Div6 = 0b0101,   // SYSCLK divided by 6
    Div10 = 0b0110,  // SYSCLK divided by 10
    Div32 = 0b0111,  // SYSCLK divided by 32
    Div2 = 0b1000,   // SYSCLK divided by 2
    Div4 = 0b1001,   // SYSCLK divided by 4
    Div8 = 0b1010,   // SYSCLK divided by 8
    Div16 = 0b1011,  // SYSCLK divided by 16
    Div64 = 0b1100,  // SYSCLK divided by 64
    Div128 = 0b1101, // SYSCLK divided by 128
    Div256 = 0b1110, // SYSCLK divided by 256
    Div512 = 0b1111, // SYSCLK divided by 512
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum APBPrescaler {
    Div1 = 0b000, // No division
    Div2 = 0b100,
    Div4 = 0b101,
    Div8 = 0b110,
    Div16 = 0b111,
}

impl AHBPrescaler {
    fn from_register(value: u32) -> Self {
        match value {
            0b0001 => Self::Div3,
            0b0010 => Self::Div5,
            0b0101 => Self::Div6,
            0b0110 => Self::Div10,
            0b0111 => Self::Div32,
            0b1000 => Self::Div2,
            0b1001 => Self::Div4,
            0b1010 => Self::Div8,
            0b1011 => Self::Div16,
            0b1100 => Self::Div64,
            0b1101 => Self::Div128,
            0b1110 => Self::Div256,
            0b1111 => Self::Div512,
            // Other values: not divided
            _ => Self::Div1,
        }
    }

    /// Division factor. This is not the value of the register field.
    pub fn divisor(self) -> usize {
        match self {
            Self::Div1 => 1,
            Self::Div2 => 2,
            Self::Div3 => 3,
            Self::Div4 => 4,
            Self::Div5 => 5,
            Self::Div6 => 6,
            Self::Div8 => 8,
            Self::Div10 => 10,
            Self::Div16 => 16,
            Self::Div32 => 32,
            Self::Div64 => 64,
            Self::Div128 => 128,
            Self::Div256 => 256,
            Self::Div512 => 512,
        }
    }
}

impl APBPrescaler {
    fn from_register(value: u32) -> Self {
        match value {
            0b100 => Self::Div2,
            0b101 => Self::Div4,
            0b110 => Self::Div8,
            0b111 => Self::Div16,
            // 0b0xx: not divided
            _ => Self::Div1,
        }
    }

    /// Division factor. This is not the value of the register field.
    pub fn divisor(self) -> usize {
        match self {
            Self::Div1 => 1,
            Self::Div2 => 2,
            Self::Div4 => 4,
            Self::Div8 => 8,
            Self::Div16 => 16,
        }
    }
}
