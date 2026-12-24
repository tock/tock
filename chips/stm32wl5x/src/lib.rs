// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Peripheral implementations for the STM32WL5x MCUs (STM32WL55xx and
//! STM32WL54xx).
//!
//! Reference manual: RM0453.

#![no_std]

pub mod chip;
pub mod chip_specific;
pub mod nvic;

// Peripherals
pub mod dbg;
pub mod device_signature;
pub mod exti;
pub mod flash;
pub mod gpio;
pub mod i2c;
pub mod pwr;
pub mod rcc;
pub mod spi;
pub mod subghz_radio;
pub mod syscfg;
pub mod tim2;
pub mod usart;

// Clocks
pub mod clocks;

#[cfg(test)]
mod tests;

use cortexm4::{CortexM4, CortexMVariant, initialize_ram_jump_to_main, unhandled_interrupt};

extern "C" {
    // _estack is not really a function, but it makes the types work
    // You should never actually invoke it!!
    fn _estack();
}

#[cfg_attr(
    all(target_arch = "arm", target_os = "none"),
    link_section = ".vectors"
)]
// used Ensures that the symbol is kept until the final binary
#[cfg_attr(all(target_arch = "arm", target_os = "none"), used)]
pub static BASE_VECTORS: [unsafe extern "C" fn(); 16] = [
    _estack,
    initialize_ram_jump_to_main,
    unhandled_interrupt,          // NMI
    CortexM4::HARD_FAULT_HANDLER, // Hard Fault
    unhandled_interrupt,          // MemManage
    unhandled_interrupt,          // BusFault
    unhandled_interrupt,          // UsageFault
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    unhandled_interrupt,
    CortexM4::SVC_HANDLER, // SVC
    unhandled_interrupt,   // DebugMon
    unhandled_interrupt,
    unhandled_interrupt,       // PendSV
    CortexM4::SYSTICK_HANDLER, // SysTick
];

// CPU1 vector table (RM0453, table 89).
#[cfg_attr(all(target_arch = "arm", target_os = "none"), link_section = ".irqs")]
// `used` ensures that the symbol is kept until the final binary. However, as of
// May 2020, due to the compilation process, there must be some other compiled
// code here to make sure the object file is kept around. That means at minimum
// there must be an `init()` function here so that compiler does not just ignore
// the `IRQS` object. See https://github.com/rust-lang/rust/issues/56639 for a
// related discussion.
#[cfg_attr(all(target_arch = "arm", target_os = "none"), used)]
pub static IRQS: [unsafe extern "C" fn(); 62] = [
    CortexM4::GENERIC_ISR, // WWDG (0)
    CortexM4::GENERIC_ISR, // PVD (1)
    CortexM4::GENERIC_ISR, // TAMP_STAMP (2)
    CortexM4::GENERIC_ISR, // RTC_WKUP (3)
    CortexM4::GENERIC_ISR, // FLASH (4)
    CortexM4::GENERIC_ISR, // RCC (5)
    CortexM4::GENERIC_ISR, // EXTI0 (6)
    CortexM4::GENERIC_ISR, // EXTI1 (7)
    CortexM4::GENERIC_ISR, // EXTI2 (8)
    CortexM4::GENERIC_ISR, // EXTI3 (9)
    CortexM4::GENERIC_ISR, // EXTI4 (10)
    CortexM4::GENERIC_ISR, // DMA1_CH1 (11)
    CortexM4::GENERIC_ISR, // DMA1_CH2 (12)
    CortexM4::GENERIC_ISR, // DMA1_CH3 (13)
    CortexM4::GENERIC_ISR, // DMA1_CH4 (14)
    CortexM4::GENERIC_ISR, // DMA1_CH5 (15)
    CortexM4::GENERIC_ISR, // DMA1_CH6 (16)
    CortexM4::GENERIC_ISR, // DMA1_CH7 (17)
    CortexM4::GENERIC_ISR, // ADC (18)
    CortexM4::GENERIC_ISR, // DAC (19)
    CortexM4::GENERIC_ISR, // C2SEV, PWR_C2H (20)
    CortexM4::GENERIC_ISR, // COMP (21)
    CortexM4::GENERIC_ISR, // EXTI9_5 (22)
    CortexM4::GENERIC_ISR, // TIM1_BRK (23)
    CortexM4::GENERIC_ISR, // TIM1_UP (24)
    CortexM4::GENERIC_ISR, // TIM1_TRG_COM (25)
    CortexM4::GENERIC_ISR, // TIM1_CC (26)
    CortexM4::GENERIC_ISR, // TIM2 (27)
    CortexM4::GENERIC_ISR, // TIM16 (28)
    CortexM4::GENERIC_ISR, // TIM17 (29)
    CortexM4::GENERIC_ISR, // I2C1_EV (30)
    CortexM4::GENERIC_ISR, // I2C1_ER (31)
    CortexM4::GENERIC_ISR, // I2C2_EV (32)
    CortexM4::GENERIC_ISR, // I2C2_ER (33)
    CortexM4::GENERIC_ISR, // SPI1 (34)
    CortexM4::GENERIC_ISR, // SPI2S2 (35)
    CortexM4::GENERIC_ISR, // USART1 (36)
    CortexM4::GENERIC_ISR, // USART2 (37)
    CortexM4::GENERIC_ISR, // LPUART1 (38)
    CortexM4::GENERIC_ISR, // LPTIM1 (39)
    CortexM4::GENERIC_ISR, // LPTIM2 (40)
    CortexM4::GENERIC_ISR, // EXTI15_10 (41)
    CortexM4::GENERIC_ISR, // RTC_ALARM (42)
    CortexM4::GENERIC_ISR, // LPTIM3 (43)
    CortexM4::GENERIC_ISR, // SUBGHZ_SPI (44)
    CortexM4::GENERIC_ISR, // IPCC_C1_RX (45)
    CortexM4::GENERIC_ISR, // IPCC_C1_TX (46)
    CortexM4::GENERIC_ISR, // HSEM (47)
    CortexM4::GENERIC_ISR, // I2C3_EV (48)
    CortexM4::GENERIC_ISR, // I2C3_ER (49)
    CortexM4::GENERIC_ISR, // RADIO_IRQ_BUSY (50)
    CortexM4::GENERIC_ISR, // AES (51)
    CortexM4::GENERIC_ISR, // TRNG (52)
    CortexM4::GENERIC_ISR, // PKA (53)
    CortexM4::GENERIC_ISR, // DMA2_CH1 (54)
    CortexM4::GENERIC_ISR, // DMA2_CH2 (55)
    CortexM4::GENERIC_ISR, // DMA2_CH3 (56)
    CortexM4::GENERIC_ISR, // DMA2_CH4 (57)
    CortexM4::GENERIC_ISR, // DMA2_CH5 (58)
    CortexM4::GENERIC_ISR, // DMA2_CH6 (59)
    CortexM4::GENERIC_ISR, // DMA2_CH7 (60)
    CortexM4::GENERIC_ISR, // DMAMUX1_OVR (61)
];
