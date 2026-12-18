// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};

/// Check that the app receives several rounds of random numbers.
#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "rng",
    requires: &[Requirement::Uart],
    apps: &[App::LibtockCExample("tests/rng")],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect("Randomness:"),
        &Expect("Randomness:"),
        &Expect("Randomness:"),
        &Expect("Randomness:"),
    ],
};
