// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Sleep};
use super::util::screen::ScreenCaptureSha256;
use super::{App, Requirement, TESTS, TestCase};
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "led_odd",
    requires: &[Requirement::Uart, Requirement::ScreenCapture],
    apps: &[App::LibtockCExample("tests/led/led-odd")],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect("Entering main loop"),
        // Give the app time to draw:
        &Sleep(Duration::from_millis(500)),
        &ScreenCaptureSha256("c4d49a185592f23074ae5b83caa7d506967fbe8f93a547fa60de93bc2ddd282f"),
    ],
};
