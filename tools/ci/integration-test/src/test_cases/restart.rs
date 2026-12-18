// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};

/// Check that an app which restarts itself starts over with its initial state.
#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "restart",
    requires: &[Requirement::Uart],
    apps: &[App::LibtockCExample("tests/restart")],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect(STATE),
        &Expect("Restarting."),
        &Expect(STATE),
        &Expect("Restarting."),
        &Expect(STATE),
        &Expect("Restarting."),
    ],
};

/// State which the app prints after each start.
const STATE: &str = "Testing restart. x=1 (should be 1), z=0 (should be 0)";
