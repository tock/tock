// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};

/// Check that an app can print a message longer than 64 bytes, followed by a
/// short one.
#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "printf_long",
    requires: &[Requirement::Uart],
    apps: &[App::LibtockCExample("tests/printf_long")],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect(
            "Hi welcome to Tock. This test makes sure that a greater than 64 byte message can \
             be printed.",
        ),
        &Expect("And a short message."),
    ],
};
