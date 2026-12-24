// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Peripheral clocks (RM0453, sections 7.2 and 7.4.15 to 7.4.21).

use kernel::platform::chip::ClockInterface;

use crate::clocks::Stm32wl5xClocks;
use crate::rcc::prescaler::APBPrescaler;

pub struct PeripheralClock<'a> {
    pub clock: PeripheralClockType,
    clocks: &'a dyn Stm32wl5xClocks,
}

/// Bus + Clock name for the peripherals
pub enum PeripheralClockType {
    AHB1(HCLK1),
    AHB2(HCLK2),
    AHB3(HCLK3),
    APB1(PCLK1),
    APB2(PCLK2),
    APB3(PCLK3),
}

/// Peripherals clocked by HCLK1
pub enum HCLK1 {
    DMA1,
    DMA2,
    DMAMUX1,
    CRC,
}

/// Peripherals clocked by HCLK1, on the AHB2 bus
pub enum HCLK2 {
    GPIOA,
    GPIOB,
    GPIOC,
    GPIOH,
}

/// Peripherals clocked by HCLK3
pub enum HCLK3 {
    PKA,
    AES,
    RNG,
    HSEM,
    IPCC,
    FLASH,
}

/// Peripherals clocked by PCLK1
pub enum PCLK1 {
    TIM2,
    RTCAPB,
    WWDG,
    SPI2S2,
    USART2,
    I2C1,
    I2C2,
    I2C3,
    DAC,
    LPTIM1,
    LPUART1,
    LPTIM2,
    LPTIM3,
}

/// Peripherals clocked by PCLK2
pub enum PCLK2 {
    ADC,
    TIM1,
    SPI1,
    USART1,
    TIM16,
    TIM17,
}

/// Peripherals clocked by PCLK3
pub enum PCLK3 {
    SUBGHZSPI,
}

impl<'a> PeripheralClock<'a> {
    pub const fn new(clock: PeripheralClockType, clocks: &'a dyn Stm32wl5xClocks) -> Self {
        Self { clock, clocks }
    }

    /// Get the frequency in Hz of the bus clock of the peripheral, or of the timer
    /// clock for the TIMx peripherals.
    pub fn get_frequency(&self) -> u32 {
        // The timer clock is HCLK1 if the APB prescaler is 1, and twice PCLK
        // otherwise.
        fn timer_frequency(hclk1: usize, prescaler: APBPrescaler) -> usize {
            match prescaler {
                APBPrescaler::Div1 => hclk1,
                _ => hclk1 / prescaler.divisor() * 2,
            }
        }

        let rcc = self.clocks.get_rcc();
        let hclk1 = self.clocks.get_ahb_frequency();
        let frequency = match self.clock {
            PeripheralClockType::AHB1(_) | PeripheralClockType::AHB2(_) => hclk1,
            PeripheralClockType::AHB3(_) | PeripheralClockType::APB3(_) => {
                self.clocks.get_shared_ahb_frequency_hz()
            }
            PeripheralClockType::APB1(ref v) => {
                let prescaler = rcc.get_apb1_prescaler();
                match v {
                    PCLK1::TIM2 => timer_frequency(hclk1, prescaler),
                    _ => hclk1 / prescaler.divisor(),
                }
            }
            PeripheralClockType::APB2(ref v) => {
                let prescaler = rcc.get_apb2_prescaler();
                match v {
                    PCLK2::TIM1 | PCLK2::TIM16 | PCLK2::TIM17 => timer_frequency(hclk1, prescaler),
                    _ => hclk1 / prescaler.divisor(),
                }
            }
        };
        frequency as u32
    }

    /// Enable HSI16 and select it as the kernel clock of an I2C peripheral. This
    /// has no effect for the other peripherals.
    pub(crate) fn select_hsi16_kernel_clock(&self) {
        let rcc = self.clocks.get_rcc();
        match self.clock {
            PeripheralClockType::APB1(PCLK1::I2C1) => rcc.select_i2c1_hsi16(),
            PeripheralClockType::APB1(PCLK1::I2C2) => rcc.select_i2c2_hsi16(),
            PeripheralClockType::APB1(PCLK1::I2C3) => rcc.select_i2c3_hsi16(),
            _ => return,
        }
        rcc.set_hsi_enable(true);
    }

    fn set_enabled(&self, enable: bool) {
        let rcc = self.clocks.get_rcc();
        match self.clock {
            PeripheralClockType::AHB1(ref v) => match v {
                HCLK1::DMA1 => rcc.set_dma1_clock_enable(enable),
                HCLK1::DMA2 => rcc.set_dma2_clock_enable(enable),
                HCLK1::DMAMUX1 => rcc.set_dmamux1_clock_enable(enable),
                HCLK1::CRC => rcc.set_crc_clock_enable(enable),
            },
            PeripheralClockType::AHB2(ref v) => match v {
                HCLK2::GPIOA => rcc.set_gpioa_enable(enable),
                HCLK2::GPIOB => rcc.set_gpiob_enable(enable),
                HCLK2::GPIOC => rcc.set_gpioc_enable(enable),
                HCLK2::GPIOH => rcc.set_gpioh_enable(enable),
            },
            PeripheralClockType::AHB3(ref v) => match v {
                HCLK3::PKA => rcc.set_pka_clock_enable(enable),
                HCLK3::AES => rcc.set_aes_clock_enable(enable),
                HCLK3::RNG => rcc.set_rng_clock_enable(enable),
                HCLK3::HSEM => rcc.set_hsem_clock_enable(enable),
                HCLK3::IPCC => rcc.set_ipcc_clock_enable(enable),
                HCLK3::FLASH => rcc.set_flash_clock_enable(enable),
            },
            PeripheralClockType::APB1(ref v) => match v {
                PCLK1::TIM2 => rcc.set_tim2_enable(enable),
                PCLK1::RTCAPB => rcc.set_rtcapb_clock_enable(enable),
                PCLK1::WWDG => rcc.set_wwdg_clock_enable(enable),
                PCLK1::SPI2S2 => rcc.set_spi2s2_clock_enable(enable),
                PCLK1::USART2 => rcc.set_usart2_clock_enable(enable),
                PCLK1::I2C1 => rcc.set_i2c1_enable(enable),
                PCLK1::I2C2 => rcc.set_i2c2_enable(enable),
                PCLK1::I2C3 => rcc.set_i2c3_enable(enable),
                PCLK1::DAC => rcc.set_dac_clock_enable(enable),
                PCLK1::LPTIM1 => rcc.set_lptim1_enable(enable),
                PCLK1::LPUART1 => rcc.set_lpuart1_clock_enable(enable),
                PCLK1::LPTIM2 => rcc.set_lptim2_enable(enable),
                PCLK1::LPTIM3 => rcc.set_lptim3_enable(enable),
            },
            PeripheralClockType::APB2(ref v) => match v {
                PCLK2::ADC => rcc.set_adc_clock_enable(enable),
                PCLK2::TIM1 => rcc.set_tim1_enable(enable),
                PCLK2::SPI1 => rcc.set_spi1_clock_enable(enable),
                PCLK2::USART1 => rcc.set_usart1_clock_enable(enable),
                PCLK2::TIM16 => rcc.set_tim16_enable(enable),
                PCLK2::TIM17 => rcc.set_tim17_enable(enable),
            },
            PeripheralClockType::APB3(ref v) => match v {
                PCLK3::SUBGHZSPI => rcc.set_subghzspi_clock_enable(enable),
            },
        }
    }
}

impl ClockInterface for PeripheralClock<'_> {
    fn is_enabled(&self) -> bool {
        let rcc = self.clocks.get_rcc();
        match self.clock {
            PeripheralClockType::AHB1(ref v) => match v {
                HCLK1::DMA1 => rcc.is_enabled_dma1_clock(),
                HCLK1::DMA2 => rcc.is_enabled_dma2_clock(),
                HCLK1::DMAMUX1 => rcc.is_enabled_dmamux1_clock(),
                HCLK1::CRC => rcc.is_enabled_crc_clock(),
            },
            PeripheralClockType::AHB2(ref v) => match v {
                HCLK2::GPIOA => rcc.is_enabled_gpioa_clock(),
                HCLK2::GPIOB => rcc.is_enabled_gpiob_clock(),
                HCLK2::GPIOC => rcc.is_enabled_gpioc_clock(),
                HCLK2::GPIOH => rcc.is_enabled_gpioh_clock(),
            },
            PeripheralClockType::AHB3(ref v) => match v {
                HCLK3::PKA => rcc.is_enabled_pka_clock(),
                HCLK3::AES => rcc.is_enabled_aes_clock(),
                HCLK3::RNG => rcc.is_enabled_rng_clock(),
                HCLK3::HSEM => rcc.is_enabled_hsem_clock(),
                HCLK3::IPCC => rcc.is_enabled_ipcc_clock(),
                HCLK3::FLASH => rcc.is_enabled_flash_clock(),
            },
            PeripheralClockType::APB1(ref v) => match v {
                PCLK1::TIM2 => rcc.is_enabled_tim2_clock(),
                PCLK1::RTCAPB => rcc.is_enabled_rtcapb_clock(),
                PCLK1::WWDG => rcc.is_enabled_wwdg_clock(),
                PCLK1::SPI2S2 => rcc.is_spi2s2_clock_enabled(),
                PCLK1::USART2 => rcc.is_usart2_clock_enabled(),
                PCLK1::I2C1 => rcc.is_enabled_i2c1_clock(),
                PCLK1::I2C2 => rcc.is_enabled_i2c2_clock(),
                PCLK1::I2C3 => rcc.is_enabled_i2c3_clock(),
                PCLK1::DAC => rcc.is_enabled_dac_clock(),
                PCLK1::LPTIM1 => rcc.is_enabled_lptim1_clock(),
                PCLK1::LPUART1 => rcc.is_lpuart1_clock_enabled(),
                PCLK1::LPTIM2 => rcc.is_enabled_lptim2_clock(),
                PCLK1::LPTIM3 => rcc.is_enabled_lptim3_clock(),
            },
            PeripheralClockType::APB2(ref v) => match v {
                PCLK2::ADC => rcc.is_enabled_adc_clock(),
                PCLK2::TIM1 => rcc.is_enabled_tim1_clock(),
                PCLK2::SPI1 => rcc.is_spi1_clock_enabled(),
                PCLK2::USART1 => rcc.is_usart1_clock_enabled(),
                PCLK2::TIM16 => rcc.is_enabled_tim16_clock(),
                PCLK2::TIM17 => rcc.is_enabled_tim17_clock(),
            },
            PeripheralClockType::APB3(ref v) => match v {
                PCLK3::SUBGHZSPI => rcc.is_enabled_subghzspi_clock(),
            },
        }
    }

    fn enable(&self) {
        self.set_enabled(true);
    }

    fn disable(&self) {
        self.set_enabled(false);
    }
}
