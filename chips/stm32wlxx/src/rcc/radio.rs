// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use crate::rcc::registers::{APB3ENR, CSR, Rcc};
use tock_registers_v0::interfaces::{ReadWriteable, Readable};

impl Rcc {
    pub(crate) fn reset_sub_radio(&self) {
        self.registers().csr.modify(CSR::RFRST::SET);
        self.registers().csr.modify(CSR::RFRST::CLEAR);
    }

    pub(crate) fn is_enabled_subghzspi_clock(&self) -> bool {
        self.registers().apb3enr.is_set(APB3ENR::SUBGHZSPIEN)
    }

    pub(crate) fn set_subghzspi_clock_enable(&self, enable: bool) {
        self.registers()
            .apb3enr
            .modify(APB3ENR::SUBGHZSPIEN.val(u32::from(enable)));
    }
}
