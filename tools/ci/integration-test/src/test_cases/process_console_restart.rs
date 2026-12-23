// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Within};
use super::util::process_console::{list, process_pid};
use super::{App, Requirement, TESTS, TestCase};
use crate::boards::hifive1_qemu::HIFIVE1_QEMU;
use anyhow::ensure;
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "process_console_restart",
    requires: &[Requirement::Uart, Requirement::ProcessConsole],
    apps: &[App::LibtockCExample("tests/whileone")],
    build_only_apps: &[],
    known_broken: &[(
        &HIFIVE1_QEMU,
        "QEMU's SiFive UART corrupts or drops the input the board receives",
    )],
    steps: &[
        &Expect("tock$ "),
        &Within(Duration::from_secs(30), |ctx| {
            let before = process_pid(&list(ctx)?, "whileone")?;
            ctx.send("terminate whileone\r\n")?;
            ctx.expect("tock$ ")?;
            ctx.send("boot whileone\r\n")?;
            ctx.expect("tock$ ")?;
            let after = process_pid(&list(ctx)?, "whileone")?;
            ensure!(after > before, "PID did not increase: {before} -> {after}");
            Ok(())
        }),
    ],
};
