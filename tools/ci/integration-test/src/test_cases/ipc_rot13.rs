// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};

#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "ipc_rot13",
    requires: &[Requirement::Uart, Requirement::IpcDriver],
    apps: &[
        App::LibtockCExample("rot13_client"),
        App::LibtockCExample("rot13_service"),
    ],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[
        &Expect("12: Hello World!"),
        &Expect("12: Uryyb Jbeyq!"),
        &Expect("12: Hello World!"),
        &Expect("12: Uryyb Jbeyq!"),
    ],
};
