// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

#![allow(non_upper_case_globals)]

pub const WWDG: u32 = 0;
pub const PVD: u32 = 1;
pub const TAMP_STAMP: u32 = 2;
pub const RTC_WKUP: u32 = 3;
pub const FLASH: u32 = 4;
pub const RCC: u32 = 5;
pub const EXTI0: u32 = 6;
pub const EXTI1: u32 = 7;
pub const EXTI2: u32 = 8;
pub const EXTI3: u32 = 9;
pub const EXTI4: u32 = 10;
pub const DMA1_CH1: u32 = 11;
pub const DMA1_CH2: u32 = 12;
pub const DMA1_CH3: u32 = 13;
pub const DMA1_CH4: u32 = 14;
pub const DMA1_CH5: u32 = 15;
pub const DMA1_CH6: u32 = 16;
pub const DMA1_CH7: u32 = 17;
pub const ADC: u32 = 18;
pub const DAC: u32 = 19;
/// STM32WL5x only: CPU2 SEV through EXTI line 40 and PWR CPU2 HOLD wake-up
pub const C2SEV_PWR_C2H: u32 = 20;
pub const COMP: u32 = 21;
pub const EXTI9_5: u32 = 22;
pub const TIM1_BRK: u32 = 23;
pub const TIM1_UP: u32 = 24;
pub const TIM1_TRG_COM: u32 = 25;
pub const TIM1_CC: u32 = 26;
pub const TIM2: u32 = 27;
pub const TIM16: u32 = 28;
pub const TIM17: u32 = 29;
pub const I2C1_EV: u32 = 30;
pub const I2C1_ER: u32 = 31;
pub const I2C2_EV: u32 = 32;
pub const I2C2_ER: u32 = 33;
pub const SPI1: u32 = 34;
pub const SPI2S2: u32 = 35;
pub const USART1: u32 = 36;
pub const USART2: u32 = 37;
pub const LPUART1: u32 = 38;
pub const LPTIM1: u32 = 39;
pub const LPTIM2: u32 = 40;
pub const EXTI15_10: u32 = 41;
pub const RTC_Alarm: u32 = 42;
pub const LPTIM3: u32 = 43;
pub const SUBGHZ_SPI: u32 = 44;
/// STM32WL5x only
pub const IPCC_C1_RX: u32 = 45;
/// STM32WL5x only
pub const IPCC_C1_TX: u32 = 46;
pub const HSEM: u32 = 47;
pub const I2C3_EV: u32 = 48;
pub const I2C3_ER: u32 = 49;
pub const RADIO_IRQ: u32 = 50;
pub const AES: u32 = 51;
pub const TRNG: u32 = 52;
pub const PKA: u32 = 53;
pub const DMA2_CH1: u32 = 54;
pub const DMA2_CH2: u32 = 55;
pub const DMA2_CH3: u32 = 56;
pub const DMA2_CH4: u32 = 57;
pub const DMA2_CH5: u32 = 58;
pub const DMA2_CH6: u32 = 59;
pub const DMA2_CH7: u32 = 60;
pub const DMAMUX1_OVR: u32 = 61;
