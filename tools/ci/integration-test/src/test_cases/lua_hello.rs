// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};
use crate::boards::earlgrey_cw310_qemu::EARLGREY_CW310_QEMU;
use crate::boards::hifive1_qemu::HIFIVE1_QEMU;
use crate::boards::qemu_rv32_virt::QEMU_RV32_VIRT;
use crate::boards::qemu_rv64_virt::QEMU_RV64_VIRT;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "lua_hello",
    requires: &[Requirement::Uart],
    apps: &[App::LibtockCExample("lua-hello")],
    build_only_apps: &[],
    known_broken: &[
        (
            &EARLGREY_CW310_QEMU,
            "the app faults (not yet investigated)",
        ),
        (
            &HIFIVE1_QEMU,
            "QEMU exits while the app runs (not yet investigated)",
        ),
        (
            &QEMU_RV32_VIRT,
            "the app faults, and QEMU exits (not yet investigated)",
        ),
        (
            &QEMU_RV64_VIRT,
            "the app runs, but never prints (cause not yet investigated)",
        ),
    ],
    steps: &[&Expect("Hello from Lua!")],
};
