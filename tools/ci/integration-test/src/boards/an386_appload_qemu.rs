// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Arm MPS2 board with an AN386 FPGA image (Cortex-M4), emulated by QEMU, with a
//! kernel which loads apps sent to it over a second UART.

use crate::boards::families::qemu::{Boot, Layout, Qemu, TIMING};
use crate::boards::{BOARDS, Board};
use crate::test_cases::Requirement;

#[linkme::distributed_slice(BOARDS)]
pub static AN386_APPLOAD_QEMU: Board = Board {
    name: "an386_appload_qemu",
    dir: "boards/configurations/qemu_arm_mps2_an386/qemu_arm_mps2_an386-test-apploader",
    kernel: "target/thumbv7em-none-eabi/release/qemu_arm_mps2_an386-test-apploader.bin",
    libtock_c_targets: &["cortex-m4"],
    // The kernel connects the second UART to a second console driver, which
    // apps such as libtock-c's `loader-ymodem` read:
    meets_requirements: &[
        Requirement::Uart,
        Requirement::SecondUart,
        Requirement::ProcessConsole,
        Requirement::IsolatedNonvolatileStorageDriver,
    ],
    check_test_unsupported: |_| Ok(()),
    timing: TIMING,
    open: |tock| {
        Box::new(Qemu::new(
            &AN386_APPLOAD_QEMU,
            tock,
            Layout {
                board: "mps2_an386",
                kernel: 0x0000_0000,
                apps: 0x0004_0000,
                // QEMU loads the kernel from its ELF or binary at 0x0, and the
                // apps from an image of the apps region:
                boot: Boot::KernelAndApps { flash: 0x0000_0000 },
            },
        ))
    },
};
