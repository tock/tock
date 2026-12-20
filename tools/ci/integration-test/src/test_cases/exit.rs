// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Within};
use super::util::process_console::{check_process_state, list};
use super::{App, Requirement, TESTS, TestCase};
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "exit",
    requires: &[Requirement::Uart, Requirement::ProcessConsole],
    apps: &[App::LibtockCExample("tests/exit")],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect("Testing exit."),
        &Expect("Exiting."),
        &Within(Duration::from_secs(10), |ctx| {
            check_process_state(&list(ctx)?, "exit", "Terminated")
        }),
    ],
};
