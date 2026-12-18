// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};
use crate::boards::earlgrey_cw310_qemu::EARLGREY_CW310_QEMU;

/// Check that an app which prints in a loop keeps printing.
#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "hello_loop",
    requires: &[Requirement::Uart],
    apps: &[App::LibtockCExample("tests/hello_loop")],
    build_only_apps: &[],
    known_broken: &[(
        &EARLGREY_CW310_QEMU,
        "the app stops at its first delay (not yet investigated)",
    )],
    steps: &[
        &Expect("Hello"),
        &Expect("Hello"),
        &Expect("Hello"),
        &Expect("Hello"),
        &Expect("Hello"),
    ],
};
