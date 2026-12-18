// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! QEMU `virt` machine with a 32-bit RISC-V CPU.

use crate::boards::families::qemu::{Boot, Layout, Qemu, TIMING};
use crate::boards::{BOARDS, Board};
use crate::test_cases::Requirement;

#[linkme::distributed_slice(BOARDS)]
pub static QEMU_RV32_VIRT: Board = Board {
    name: "qemu_rv32_virt",
    dir: "boards/configurations/qemu_rv32_virt/qemu_rv32_virt-test-ci",
    kernel: "target/riscv32imac-unknown-none-elf/release/qemu_rv32_virt-test-ci.bin",
    libtock_c_targets: &[
        "rv32imac|rv32imac.0x80100080.0x80300000|0x80100080|0x80300000",
        "rv32imac|rv32imac.0x80110080.0x80310000|0x80110080|0x80310000",
        "rv32imac|rv32imac.0x80130080.0x80330000|0x80130080|0x80330000",
        "rv32imac|rv32imac.0x80180080.0x80380000|0x80180080|0x80380000",
    ],
    meets_requirements: &[
        Requirement::Uart,
        Requirement::ProcessConsole,
        Requirement::IpcDriver,
        Requirement::ShaDriver,
        Requirement::SyscallReturnTestDriver,
        Requirement::IsolatedNonvolatileStorageDriver,
    ],
    check_test_unsupported: |_| Ok(()),
    timing: TIMING,
    open: |tock| {
        Box::new(Qemu::new(
            &QEMU_RV32_VIRT,
            tock,
            Layout {
                board: "qemu_rv32_virt",
                kernel: 0x8000_0000,
                apps: 0x8010_0000,
                boot: Boot::FlashFile,
            },
        ))
    },
};
