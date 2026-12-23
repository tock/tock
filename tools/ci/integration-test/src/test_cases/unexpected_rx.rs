// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::{Expect, Send};
use super::{App, Requirement, TESTS, TestCase};

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "unexpected_rx",
    requires: &[Requirement::Uart],
    apps: &[App::LibtockCExample("c_hello")],
    build_only_apps: &[],
    known_broken: &[],
    // Typed as the board starts, before anything reads the console.
    steps: &[&Send("a"), &Expect("Hello World!")],
};
