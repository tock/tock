// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Arm MPS2 board with an AN385 FPGA image (Cortex-M3), emulated by QEMU.

use crate::boards::families::qemu::{Boot, Layout, Qemu, TIMING};
use crate::boards::{BOARDS, Board};
use crate::test_cases::Requirement;

#[linkme::distributed_slice(BOARDS)]
pub static AN385_QEMU: Board = Board {
    name: "an385_qemu",
    dir: "boards/qemu_arm_mps2/an385",
    kernel: "target/thumbv7m-none-eabi/release/mps2-an385.bin",
    libtock_c_targets: &["cortex-m3"],
    meets_requirements: &[Requirement::Uart, Requirement::ProcessConsole],
    check_test_unsupported: |_| Ok(()),
    timing: TIMING,
    open: |tock| {
        Box::new(Qemu::new(
            &AN385_QEMU,
            tock,
            Layout {
                board: "mps2_an385",
                kernel: 0x0000_0000,
                apps: 0x0004_0000,
                // QEMU loads the kernel from its ELF or binary at 0x0, and the
                // apps from an image of the apps region:
                boot: Boot::KernelAndApps { flash: 0x0000_0000 },
            },
        ))
    },
};
