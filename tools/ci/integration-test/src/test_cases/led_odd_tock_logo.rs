// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Sleep};
use super::util::screen::ScreenCaptureSha256;
use super::{App, Requirement, TESTS, TestCase};
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "led_odd_tock_logo",
    requires: &[Requirement::Uart, Requirement::ScreenCapture],
    apps: &[
        App::LibtockCExample("tests/led/led-odd"),
        App::LibtockCExample("tests/u8g2-demos/tock-logo"),
    ],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect("Entering main loop"),
        // Give the app time to draw:
        &Sleep(Duration::from_millis(500)),
        &ScreenCaptureSha256("bfec0b5a3c5b72edb6128c7c9b6690b56d7ac93e1047d9ef45a22be0c9b4d4fa"),
    ],
};
