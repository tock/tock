// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Sleep};
use super::util::screen::ScreenCaptureSha256;
use super::{App, Requirement, TESTS, TestCase};
use std::time::Duration;

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "tock_logo",
    requires: &[Requirement::Uart, Requirement::ScreenCapture],
    apps: &[App::LibtockCExample("tests/u8g2-demos/tock-logo")],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect("Entering main loop"),
        // Give the app time to draw:
        &Sleep(Duration::from_millis(500)),
        &ScreenCaptureSha256("4150b38c3cf468a388c0a09eb309ac8c480f692599cc0fc3e2684e0fafb5463d"),
    ],
};
