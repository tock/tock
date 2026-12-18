// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Within};
use super::{Requirement, TESTS, TestCase};
use crate::boards::an385_qemu::AN385_QEMU;
use crate::boards::an386_appload_qemu::AN386_APPLOAD_QEMU;
use crate::boards::an386_qemu::AN386_QEMU;
use crate::boards::hifive1_qemu::HIFIVE1_QEMU;
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "process_console_hardfault",
    requires: &[Requirement::Uart, Requirement::ProcessConsole],
    apps: &[],
    build_only_apps: &[],
    known_broken: &[
        (
            &AN385_QEMU,
            "the panic handler panics recursively in the HardFault handler",
        ),
        (
            &AN386_QEMU,
            "the panic handler panics recursively in the HardFault handler",
        ),
        (
            &AN386_APPLOAD_QEMU,
            "the panic handler panics recursively in the HardFault handler",
        ),
        (
            &HIFIVE1_QEMU,
            "the panic handler panics recursively in the trap handler",
        ),
    ],
    // The `hardfault` command makes the kernel fault, which ends in the
    // kernel's panic report on every architecture.
    steps: &[
        &Expect("tock$ "),
        &Within(Duration::from_secs(10), |ctx| {
            // Some kernels exit QEMU when they panic, which may close the
            // console before all of this is typed. If typing fails for any
            // other reason, the panic report below won't show up:
            let _ = ctx.send("hardfault\r\n");
            ctx.expect("Kernel version").map(drop)
        }),
    ],
};
