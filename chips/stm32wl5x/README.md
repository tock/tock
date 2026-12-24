STM32WL5x Series MicroControllers
=================================

Tock support for the ST STM32WL55 and STM32WL54 microcontrollers. These chips
combine an Arm Cortex-M4, an Arm Cortex-M0+ and a sub-GHz radio ((G)FSK, (G)MSK,
BPSK). LoRa is only available on the STM32WL55.

Tock runs on the Cortex-M4 (CPU1). The Cortex-M0+ (CPU2) is not started.

The [NUCLEO-WL55JC](../../boards/nucleo_wl55jc/README.md) board uses this crate.

## Status

The clock code has unit tests that run on the host. HSI16, the PLL, GPIO, EXTI,
USART2 and TIM2 have been tested on a NUCLEO-WL55JC. The other drivers, including
I2C, SPI and the sub-GHz radio, have not been tested on hardware yet.

| Peripheral               | Status        | Notes                                              |
|--------------------------|---------------|----------------------------------------------------|
| Clocks (MSI, HSI16, HSE) | Implemented   | Up to 48 MHz, sets the flash latency               |
| PLL                      | Implemented   | P, Q and R outputs                                 |
| GPIO, EXTI, SYSCFG       | Implemented   | Pin interrupts on both edges                       |
| USART1, USART2           | Implemented   | Interrupt-driven, 8N1 only                         |
| TIM2                     | Implemented   | Used for alarms                                    |
| I2C1, I2C2, I2C3         | Implemented   | Controller mode only                               |
| SPI1, SPI2S2             | Implemented   | Controller mode only, no I2S                       |
| Sub-GHz radio            | Partial       | SPI, interrupt and busy signals, no radio protocol |
| LPUART1, LPTIM, RTC      | Not supported |                                                    |
| ADC, DAC, DMA            | Not supported |                                                    |
| AES, PKA, RNG            | Not supported |                                                    |
| Flash programming        | Not supported | Only the latency is configured                     |
| Low-power modes          | Not supported |                                                    |
| Cortex-M0+ (CPU2), IPCC  | Not supported |                                                    |

## Clocks

After a reset, the system clock is MSI at 4 MHz. This runs it at 48 MHz, from
HSI16 and the PLL:

```rust
clocks.hsi.enable()?;
clocks.pll.configure(
    PllSource::HSI16,
    PllTargets {
        r_mhz: Some(48),
        ..Default::default()
    },
    0, // Maximum frequency error, in ppm
)?;
clocks.set_sys_clock_source(SysClockSource::PLLRCLK)?;
```

Configure the clocks before the peripherals. The drivers compute their baud
rates and prescalers from the clock frequency at the time they are configured.

## Running the tests

The unit tests run on the host, no board is needed. From this directory:

```bash
$ cargo test --lib
```

## Code layout

| Path                 | Content                                                    |
|----------------------|------------------------------------------------------------|
| `src/chip.rs`        | `Chip` implementation, default peripherals and interrupts  |
| `src/chip_specific/` | Limits of the chip: maximum frequencies, flash latency     |
| `src/clocks/`        | Clock tree: oscillators, PLL and peripheral clocks         |
| `src/rcc/`           | RCC registers, only used by `src/clocks/`                  |
| `src/tests.rs`       | Host unit tests                                            |
| `src/*.rs`           | Peripheral drivers                                         |

Several drivers are based on the [stm32wle5xx](../stm32wle5xx/README.md) crate,
which supports the single-core chips of the same family.

## Links

* [Reference manual (RM0453)](https://www.st.com/resource/en/reference_manual/rm0453-stm32wl5x-advanced-armbased-32bit-mcus-with-subghz-radio-solution-stmicroelectronics.pdf)

| Chip        | Product page                                                                              | Datasheet                                                           |
|-------------|-------------------------------------------------------------------------------------------|---------------------------------------------------------------------|
| STM32WL55JC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl55jc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl55jc.pdf)     |
| STM32WL55CC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl55cc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl55cc.pdf)     |
| STM32WL54JC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl54jc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl54jc.pdf)     |
| STM32WL54CC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl54cc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl54cc.pdf)     |
