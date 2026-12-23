// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! OpenTitan Earl Grey on a ChipWhisperer CW310, emulated by QEMU's
//! `opentitan` machine.

use crate::boards::families::qemu::{Boot, Layout, Qemu, TIMING};
use crate::boards::{BOARDS, Board};
use crate::test_cases::Requirement;

#[linkme::distributed_slice(BOARDS)]
pub static EARLGREY_CW310_QEMU: Board = Board {
    name: "earlgrey_cw310_qemu",
    dir: "boards/opentitan/earlgrey-cw310",
    kernel: "target/riscv32imc-unknown-none-elf/release/earlgrey-cw310.elf",
    libtock_c_targets: &[
        "rv32imc|rv32imc.0x20030080.0x10008000|0x20030080|0x10008000",
        "rv32imc|rv32imc.0x20040080.0x10010000|0x20040080|0x10010000",
    ],
    meets_requirements: &[Requirement::Uart],
    check_test_unsupported: |_| Ok(()),
    timing: TIMING,
    open: |tock| {
        Box::new(Qemu::new(
            &EARLGREY_CW310_QEMU,
            tock,
            Layout {
                board: "opentitan_earlgrey",
                kernel: 0x2000_0000,
                apps: 0x2003_0000,
                // QEMU loads the kernel from its ELF, and the apps from an
                // image of the apps region:
                boot: Boot::KernelAndApps { flash: 0x2000_0000 },
            },
        ))
    },
};
