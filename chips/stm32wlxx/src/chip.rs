// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2025.

//! Chip trait setup.
//!
//! Tock runs on the Cortex-M4. The Cortex-M0+ of the dual-core chips is not
//! started.

use core::fmt::Write;
use cortexm4::{CortexM4, CortexMVariant};
use kernel::platform::chip::Chip;
use kernel::platform::chip::InterruptService;

use crate::chip_specific::chip_specs::ChipSpecs as ChipSpecsTrait;
use crate::nvic;

pub struct Stm32wlxx<'a, I: InterruptService + 'a> {
    mpu: cortexm4::mpu::MPU,
    userspace_kernel_boundary: cortexm4::syscall::SysCall,
    interrupt_service: &'a I,
}

pub struct Stm32wlxxDefaultPeripherals<'a, ChipSpecs> {
    pub clocks: &'a crate::clocks::Clocks<'a, ChipSpecs>,
    pub gpio_ports: crate::gpio::GpioPorts<'a>,
    pub exti: &'a crate::exti::Exti<'a>,
    pub syscfg: &'a crate::syscfg::Syscfg,
    pub usart1: crate::usart::Usart<'a>,
    pub usart2: crate::usart::Usart<'a>,
    pub tim2: crate::tim2::Tim2<'a>,
    pub i2c1: crate::i2c::I2C<'a>,
    pub i2c2: crate::i2c::I2C<'a>,
    pub i2c3: crate::i2c::I2C<'a>,
    pub spi1: crate::spi::Spi<'a>,
    pub spi2s2: crate::spi::Spi<'a>,
    pub subghz_spi: crate::spi::Spi<'a>,
    pub subghz_radio_interrupt: crate::subghz_radio::SubGhzRadioInterrupt<'a>,
    pub pwr: crate::pwr::Pwr,
    pub uid64: crate::device_signature::Uid64,
}

impl<'a, ChipSpecs: ChipSpecsTrait> Stm32wlxxDefaultPeripherals<'a, ChipSpecs> {
    pub fn new(
        clocks: &'a crate::clocks::Clocks<'a, ChipSpecs>,
        exti: &'a crate::exti::Exti<'a>,
        syscfg: &'a crate::syscfg::Syscfg,
    ) -> Self {
        Self {
            clocks,
            gpio_ports: crate::gpio::GpioPorts::new(clocks, exti),
            exti,
            syscfg,
            usart1: crate::usart::Usart::new_usart1(clocks),
            usart2: crate::usart::Usart::new_usart2(clocks),
            tim2: crate::tim2::Tim2::new(clocks),
            i2c1: crate::i2c::I2C::new_i2c1(clocks),
            i2c2: crate::i2c::I2C::new_i2c2(clocks),
            i2c3: crate::i2c::I2C::new_i2c3(clocks),
            spi1: crate::spi::Spi::new_spi1(clocks),
            spi2s2: crate::spi::Spi::new_spi2s2(clocks),
            subghz_spi: crate::spi::Spi::new_subghzspi(clocks),
            subghz_radio_interrupt: crate::subghz_radio::SubGhzRadioInterrupt::new(),
            pwr: crate::pwr::Pwr::new(),
            uid64: crate::device_signature::Uid64::new(),
        }
    }

    // Setup any circular dependencies and register deferred calls
    pub fn setup_circular_deps(&'static self) {
        self.gpio_ports.setup_circular_deps();
        kernel::deferred_call::DeferredCallClient::register(&self.usart1);
        kernel::deferred_call::DeferredCallClient::register(&self.usart2);
    }
}

impl<ChipSpecs: ChipSpecsTrait> InterruptService for Stm32wlxxDefaultPeripherals<'_, ChipSpecs> {
    fn service_interrupt(&self, interrupt: u32) -> bool {
        match interrupt {
            nvic::USART1 => self.usart1.handle_interrupt(),
            nvic::USART2 => self.usart2.handle_interrupt(),
            nvic::TIM2 => self.tim2.handle_interrupt(),

            nvic::I2C1_EV => self.i2c1.handle_event(),
            nvic::I2C1_ER => self.i2c1.handle_error_event(),
            nvic::I2C2_EV => self.i2c2.handle_event(),
            nvic::I2C2_ER => self.i2c2.handle_error_event(),
            nvic::I2C3_EV => self.i2c3.handle_event(),
            nvic::I2C3_ER => self.i2c3.handle_error_event(),

            nvic::SPI1 => self.spi1.handle_interrupt(),
            nvic::SPI2S2 => self.spi2s2.handle_interrupt(),

            nvic::RADIO_IRQ => {
                self.subghz_radio_interrupt.handle_interrupt();
            }
            nvic::SUBGHZ_SPI => {
                self.subghz_spi.handle_interrupt();
            }
            nvic::EXTI0
            | nvic::EXTI1
            | nvic::EXTI2
            | nvic::EXTI3
            | nvic::EXTI4
            | nvic::EXTI9_5
            | nvic::EXTI15_10 => {
                self.exti.handle_interrupt();
            }
            _ => return false,
        }
        true
    }
}

impl<'a, I: InterruptService + 'a> Stm32wlxx<'a, I> {
    pub fn new(interrupt_service: &'a I) -> Self {
        // SAFETY: All STM32WLxx chips are Cortex-M4 cores with valid MPU hardware.
        let mpu = unsafe { cortexm4::mpu::new() };

        Self {
            mpu,
            userspace_kernel_boundary: cortexm4::syscall::SysCall::new(),
            interrupt_service,
        }
    }
}

impl<'a, I: InterruptService + 'a> Chip for Stm32wlxx<'a, I> {
    type MPU = cortexm4::mpu::MPU;
    type UserspaceKernelBoundary = cortexm4::syscall::SysCall;
    type ThreadIdProvider = cortexm4::thread_id::CortexMThreadIdProvider;

    fn init() {
        cortexm4::nvic::disable_all();
        cortexm4::nvic::clear_all_pending();
        cortexm4::nvic::enable_all();
    }

    fn service_pending_interrupts(&self) {
        // We have a bit of a hacky solution here to deal with a peculiarity of the
        // stm32wlxx's built in subghz radio (SX126x). The subghz radio
        // feeds directly into nvic which means we cannot configure it to
        // be rising edge triggered. To clear this interrupt, we must clear
        // the interrupt source on the internal SX126x radio via a SPI write
        // over the internal spi bus. This means that we need to mask this interrupt
        // here to prevent being stuck in the `service_pending_interrupts` loop.
        // After servicing all other pending interrupts, we then check if the subghz
        // radio interrupt is asserted (see comments in subghz_radio.rs for details
        // of handling).
        loop {
            if let Some(interrupt) =
                cortexm4::nvic::next_pending_with_mask((0, 1u128 << crate::nvic::RADIO_IRQ))
            {
                if !self.interrupt_service.service_interrupt(interrupt) {
                    panic!("unhandled interrupt {}", interrupt);
                }

                let n = cortexm4::nvic::Nvic::new(interrupt);
                n.clear_pending();
                n.enable();
            } else {
                if let Some(radio_interrupt) = cortexm4::nvic::next_pending_with_mask((
                    u128::MAX,
                    !(1u128 << crate::nvic::RADIO_IRQ),
                )) {
                    // check to confirm we masked properly
                    assert_eq!(radio_interrupt, crate::nvic::RADIO_IRQ);
                    self.interrupt_service.service_interrupt(radio_interrupt);
                    let n = cortexm4::nvic::Nvic::new(radio_interrupt);
                    n.clear_pending();
                    n.enable();
                }
                break;
            }
        }
    }

    fn has_pending_interrupts(&self) -> bool {
        cortexm4::nvic::has_pending_with_mask((0, 1u128 << crate::nvic::RADIO_IRQ))
    }

    fn mpu(&self) -> &cortexm4::mpu::MPU {
        &self.mpu
    }

    fn userspace_kernel_boundary(&self) -> &cortexm4::syscall::SysCall {
        &self.userspace_kernel_boundary
    }

    fn with_interrupts_disabled<F, R>(&self, f: F) -> R
    where
        F: FnOnce() -> R,
    {
        cortexm4::support::with_interrupts_disabled(f)
    }

    fn sleep(&self) {
        let cap = kernel::create_capability!(kernel::capabilities::CpuStateControlCapability);
        cortexm4::scb::unset_sleepdeep(&cap);
        cortexm4::support::wfi(&cap);
    }

    unsafe fn print_state(_this: Option<&Self>, write: &mut dyn Write) {
        CortexM4::print_cortexm_state(write);
    }
}
