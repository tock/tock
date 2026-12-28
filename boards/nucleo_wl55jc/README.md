ST NUCLEO-WL55JC
================

The [NUCLEO-WL55JC](https://www.st.com/en/evaluation-tools/nucleo-wl55jc.html)
is a development board for the STM32WL55JC, a microcontroller with a sub-GHz
radio. The board has an on-board ST-LINK, so a USB cable is enough to program it
and to use the console.

Tock runs on the Cortex-M4. The Cortex-M0+ is not started.

> **Status:** the console, LEDs, buttons and alarm have been tested on the board.

## Supported hardware

| Feature      | Details                                                        |
|--------------|----------------------------------------------------------------|
| Console      | USART2 on PA2 (TX) and PA3 (RX), through the ST-LINK USB port  |
| LED 0        | LD1, blue, PB15                                                |
| LED 1        | LD2, green, PB9                                                |
| LED 2        | LD3, red, PB11                                                 |
| Button 0     | B1, PA0                                                        |
| Button 1     | B2, PA1                                                        |
| Button 2     | B3, PC6                                                        |
| Alarm        | TIM2                                                           |
| System clock | 48 MHz, from HSI16 and the PLL                                 |

The sub-GHz radio, I2C and SPI are not available to apps yet. See the
[driver README](../../chips/stm32wlxx/README.md) for the state of the drivers.

## Getting started

1. Follow the [Tock Getting Started guide](../../doc/Getting_Started.md) to
   install the Rust toolchain and `tockloader`.
2. Install [OpenOCD](https://openocd.org). It must include
   `target/stm32wlx.cfg`.
3. Connect the ST-LINK USB port of the board to your computer.

### Flash the kernel

From this directory:

```bash
$ make flash
```

Use `make flash-debug` for a debug build.

> **Note:** this replaces the kernel or program on the board. Installed apps are
> stored in a separate region, which is not erased.

### Open the console

The console uses 115200 baud, 8 data bits, no parity and 1 stop bit:

```bash
$ tockloader listen
```

Press the reset button of the board. The kernel should print:

```
Initialization complete. Entering main loop...
tock$
```

Type `help` to list the commands of the process console.

## Flashing apps

`tockloader` does not know this board, so apps are written with OpenOCD. Flash
the kernel first, then build an app from
[libtock-c](https://github.com/tock/libtock-c) and write its `cortex-m4.tbf`
file at the start of the app region:

```bash
$ APP=path/to/libtock-c/examples/blink/build/cortex-m4/cortex-m4.tbf
$ openocd -f interface/stlink.cfg -f target/stm32wlx.cfg \
    -c "init; reset halt; flash write_image erase $APP 0x08020000 bin; verify_image $APP 0x08020000 bin; reset; shutdown"
```

This replaces the first app. The app stays installed when the kernel is flashed
again.

## Memory layout

| Region | Start        | Size   |
|--------|--------------|--------|
| Kernel | `0x08000000` | 128 kB |
| Apps   | `0x08020000` | 128 kB |
| RAM    | `0x20000000` | 64 kB  |

## Troubleshooting

* **OpenOCD cannot open the ST-LINK:** on Linux, install the `udev` rules that
  come with OpenOCD, then reconnect the board.
* **The red LED (LD3) blinks:** the kernel panicked. The details are printed on
  the console.
* **All LEDs are off:** this is expected when no app is installed.
