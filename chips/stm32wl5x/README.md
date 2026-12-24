STM32WL5x Series MicroControllers
=================================

Tock support for the ST STM32WL55 and STM32WL54 microcontrollers. These chips
combine an Arm Cortex-M4, an Arm Cortex-M0+ and a sub-GHz radio ((G)FSK, (G)MSK,
BPSK). LoRa is only available on the STM32WL55.

Tock runs on the Cortex-M4 (CPU1). The Cortex-M0+ (CPU2) is not started.

The drivers are in the [stm32wlxx](../stm32wlxx/README.md) crate, which lists the
supported peripherals.

## Links

* [Reference manual (RM0453)](https://www.st.com/resource/en/reference_manual/rm0453-stm32wl5x-advanced-armbased-32bit-mcus-with-subghz-radio-solution-stmicroelectronics.pdf)

| Chip        | Product page                                                                              | Datasheet                                                           |
|-------------|-------------------------------------------------------------------------------------------|---------------------------------------------------------------------|
| STM32WL55JC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl55jc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl55jc.pdf)     |
| STM32WL55CC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl55cc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl55cc.pdf)     |
| STM32WL54JC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl54jc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl54jc.pdf)     |
| STM32WL54CC | [st.com](https://www.st.com/en/microcontrollers-microprocessors/stm32wl54cc.html)         | [PDF](https://www.st.com/resource/en/datasheet/stm32wl54cc.pdf)     |
