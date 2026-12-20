// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Send, Sleep};
use super::{App, Requirement, TESTS, TestCase};
use crate::boards::hifive1_qemu::HIFIVE1_QEMU;
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "console",
    requires: &[Requirement::Uart],
    apps: &[App::LibtockCExample("tests/console/console")],
    build_only_apps: &[],
    known_broken: &[(
        &HIFIVE1_QEMU,
        "QEMU's SiFive UART corrupts or drops the input the board receives",
    )],
    steps: &[
        // The kernel prints this right before running the app, which then
        // waits for input without announcing it.
        &Expect("Entering main loop"),
        &Sleep(Duration::from_millis(100)),
        &Send("a"),
        &Expect("Got character: 'a'"),
        // The app prints this before it reads the next character. Until then,
        // the process console receives what is sent.
        &Sleep(Duration::from_millis(100)),
        &Send("R"),
        &Expect("Got character: 'R'"),
    ],
};
