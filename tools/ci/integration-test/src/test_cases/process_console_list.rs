// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Within};
use super::util::process_console::{list, process_pid};
use super::{App, Requirement, TESTS, TestCase};
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "process_console_list",
    requires: &[Requirement::Uart, Requirement::ProcessConsole],
    apps: &[
        App::LibtockCExample("c_hello"),
        App::LibtockCExample("blink"),
    ],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect("tock$ "),
        &Within(Duration::from_secs(10), |ctx| {
            let out = list(ctx)?;
            process_pid(&out, "c_hello")?;
            process_pid(&out, "blink")?;
            Ok(())
        }),
    ],
};
