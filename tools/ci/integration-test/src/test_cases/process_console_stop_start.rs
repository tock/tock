// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Within};
use super::util::process_console::{check_process_state, list};
use super::{App, Requirement, TESTS, TestCase};
use crate::boards::hifive1_qemu::HIFIVE1_QEMU;
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "process_console_stop_start",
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
            check_process_state(&list(ctx)?, "whileone", "Running")?;

            ctx.send("stop whileone\r\n")?;
            ctx.expect("tock$ ")?;
            check_process_state(&list(ctx)?, "whileone", "Stopped(Running)")?;

            ctx.send("start whileone\r\n")?;
            ctx.expect("tock$ ")?;
            check_process_state(&list(ctx)?, "whileone", "Running")
        }),
    ],
};
