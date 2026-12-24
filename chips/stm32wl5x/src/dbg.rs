// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

use kernel::utilities::StaticRef;
use tock_registers_v0::interfaces::ReadWriteable;
use tock_registers_v0::registers::{ReadOnly, ReadWrite};
use tock_registers_v0::{register_bitfields, register_structs};

register_structs! {
    /// Debug support (RM0453, section 38.12)
    DbgRegisters {
        /// Identity code register
        (0x000 => idcoder: ReadOnly<u32, IDCODER::Register>),
        /// Configuration register
        (0x004 => cr: ReadWrite<u32, CR::Register>),
        (0x008 => _reserved0),
        /// CPU1 APB1 peripheral freeze register 1
        (0x03C => apb1fzr1: ReadWrite<u32, APB1FZR1::Register>),
        /// CPU2 APB1 peripheral freeze register 1
        (0x040 => c2apb1fzr1: ReadWrite<u32>),
        /// CPU1 APB1 peripheral freeze register 2
        (0x044 => apb1fzr2: ReadWrite<u32, APB1FZR2::Register>),
        /// CPU2 APB1 peripheral freeze register 2
        (0x048 => c2apb1fzr2: ReadWrite<u32>),
        /// CPU1 APB2 peripheral freeze register
        (0x04C => apb2fzr: ReadWrite<u32, APB2FZR::Register>),
        (0x050 => @END),
    }
}

register_bitfields![u32,
    IDCODER [
        /// Device ID, 0x497 for the STM32WL5x
        DEV_ID OFFSET(0) NUMBITS(12) [],
        /// Revision
        REV_ID OFFSET(16) NUMBITS(16) []
    ],
    CR [
        /// Allow CPU1 debug in Sleep mode
        DBG_SLEEP OFFSET(0) NUMBITS(1) [],
        /// Allow CPU1 debug in Stop mode
        DBG_STOP OFFSET(1) NUMBITS(1) [],
        /// Allow CPU1 debug in Standby mode
        DBG_STANDBY OFFSET(2) NUMBITS(1) []
    ],
    APB1FZR1 [
        /// TIM2 stopped when CPU1 is halted
        DBG_TIM2_STOP OFFSET(0) NUMBITS(1) [],
        /// RTC stopped when CPU1 is halted
        DBG_RTC_STOP OFFSET(10) NUMBITS(1) [],
        /// WWDG stopped when CPU1 is halted
        DBG_WWDG_STOP OFFSET(11) NUMBITS(1) [],
        /// IWDG stopped when CPU1 is halted
        DBG_IWDG_STOP OFFSET(12) NUMBITS(1) [],
        /// I2C1 stopped when CPU1 is halted
        DBG_I2C1_STOP OFFSET(21) NUMBITS(1) [],
        /// I2C2 stopped when CPU1 is halted
        DBG_I2C2_STOP OFFSET(22) NUMBITS(1) [],
        /// I2C3 stopped when CPU1 is halted
        DBG_I2C3_STOP OFFSET(23) NUMBITS(1) [],
        /// LPTIM1 stopped when CPU1 is halted
        DBG_LPTIM1_STOP OFFSET(31) NUMBITS(1) [],
    ],
    APB1FZR2 [
        /// LPTIM2 stopped when CPU1 is halted
        DBG_LPTIM2_STOP OFFSET(5) NUMBITS(1) [],
        /// LPTIM3 stopped when CPU1 is halted
        DBG_LPTIM3_STOP OFFSET(6) NUMBITS(1) [],
    ],
    APB2FZR [
        /// TIM1 stopped when CPU1 is halted
        DBG_TIM1_STOP OFFSET(11) NUMBITS(1) [],
        /// TIM16 stopped when CPU1 is halted
        DBG_TIM16_STOP OFFSET(17) NUMBITS(1) [],
        /// TIM17 stopped when CPU1 is halted
        DBG_TIM17_STOP OFFSET(18) NUMBITS(1) [],
    ],
];

const DBG_BASE: StaticRef<DbgRegisters> =
    unsafe { StaticRef::new(0xE0042000 as *const DbgRegisters) };

pub struct Dbg {
    registers: StaticRef<DbgRegisters>,
}

impl Dbg {
    pub const fn new() -> Dbg {
        Dbg {
            registers: DBG_BASE,
        }
    }

    /// Stop TIM2 when CPU1 is halted by the debugger
    pub fn disable_tim2_counter(&self) {
        self.registers.apb1fzr1.modify(APB1FZR1::DBG_TIM2_STOP::SET);
    }
}
