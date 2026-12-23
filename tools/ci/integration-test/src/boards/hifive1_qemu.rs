// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! HiFive1 Rev B, emulated by QEMU's `sifive_e` machine.

use crate::boards::families::qemu::{Boot, Layout, Qemu, TIMING};
use crate::boards::{BOARDS, Board};
use crate::test_cases::Requirement;

#[linkme::distributed_slice(BOARDS)]
pub static HIFIVE1_QEMU: Board = Board {
    name: "hifive1_qemu",
    dir: "boards/hifive1",
    kernel: "target/riscv32imac-unknown-none-elf/release/hifive1.elf",
    libtock_c_targets: &["rv32imac|rv32imac.0x20040080.0x80002800|0x20040080|0x80002800"],
    meets_requirements: &[Requirement::Uart, Requirement::ProcessConsole],
    // The board doesn't have sufficient RAM for more than one app or large
    // apps:
    check_test_unsupported: |test| {
        if test.apps.len() > 1 {
            return Err(format!(
                "the test installs {} apps, but the board loads only one",
                test.apps.len()
            ));
        }

        if test.id == "stack_size_test02" {
            return Err("the app needs more than the 6 KiB of app RAM".into());
        }

        Ok(())
    },
    timing: TIMING,
    open: |tock| {
        Box::new(Qemu::new(
            &HIFIVE1_QEMU,
            tock,
            Layout {
                board: "hifive1b",
                kernel: 0x2001_0000,
                apps: 0x2004_0000,
                boot: Boot::KernelAndApps { flash: 0x2000_0000 },
            },
        ))
    },
};
