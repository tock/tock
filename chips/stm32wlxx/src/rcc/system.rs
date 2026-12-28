// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use crate::rcc::registers::{AHB1ENR, AHB3ENR, APB1ENR1, Rcc};
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

// Clocks of the DMA, security, flash and other system peripherals.
impl Rcc {
    pub(crate) fn is_enabled_dma1_clock(&self) -> bool {
        self.registers().ahb1enr.is_set(AHB1ENR::DMA1EN)
    }

    pub(crate) fn set_dma1_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb1enr
            .modify(AHB1ENR::DMA1EN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_dma2_clock(&self) -> bool {
        self.registers().ahb1enr.is_set(AHB1ENR::DMA2EN)
    }

    pub(crate) fn set_dma2_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb1enr
            .modify(AHB1ENR::DMA2EN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_dmamux1_clock(&self) -> bool {
        self.registers().ahb1enr.is_set(AHB1ENR::DMAMUX1EN)
    }

    pub(crate) fn set_dmamux1_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb1enr
            .modify(AHB1ENR::DMAMUX1EN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_crc_clock(&self) -> bool {
        self.registers().ahb1enr.is_set(AHB1ENR::CRCEN)
    }

    pub(crate) fn set_crc_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb1enr
            .modify(AHB1ENR::CRCEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_pka_clock(&self) -> bool {
        self.registers().ahb3enr.is_set(AHB3ENR::PKAEN)
    }

    pub(crate) fn set_pka_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb3enr
            .modify(AHB3ENR::PKAEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_aes_clock(&self) -> bool {
        self.registers().ahb3enr.is_set(AHB3ENR::AESEN)
    }

    pub(crate) fn set_aes_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb3enr
            .modify(AHB3ENR::AESEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_rng_clock(&self) -> bool {
        self.registers().ahb3enr.is_set(AHB3ENR::RNGEN)
    }

    pub(crate) fn set_rng_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb3enr
            .modify(AHB3ENR::RNGEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_hsem_clock(&self) -> bool {
        self.registers().ahb3enr.is_set(AHB3ENR::HSEMEN)
    }

    pub(crate) fn set_hsem_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb3enr
            .modify(AHB3ENR::HSEMEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_ipcc_clock(&self) -> bool {
        self.registers().ahb3enr.is_set(AHB3ENR::IPCCEN)
    }

    pub(crate) fn set_ipcc_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb3enr
            .modify(AHB3ENR::IPCCEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_flash_clock(&self) -> bool {
        self.registers().ahb3enr.is_set(AHB3ENR::FLASHEN)
    }

    pub(crate) fn set_flash_clock_enable(&self, enable: bool) {
        self.registers()
            .ahb3enr
            .modify(AHB3ENR::FLASHEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_rtcapb_clock(&self) -> bool {
        self.registers().apb1enr1.is_set(APB1ENR1::RTCAPBEN)
    }

    pub(crate) fn set_rtcapb_clock_enable(&self, enable: bool) {
        self.registers()
            .apb1enr1
            .modify(APB1ENR1::RTCAPBEN.val(u32::from(enable)));
    }

    pub(crate) fn is_enabled_wwdg_clock(&self) -> bool {
        self.registers().apb1enr1.is_set(APB1ENR1::WWDGEN)
    }

    pub(crate) fn set_wwdg_clock_enable(&self, enable: bool) {
        self.registers()
            .apb1enr1
            .modify(APB1ENR1::WWDGEN.val(u32::from(enable)));
    }
}
