// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};

/// Check that an app can write and read back its isolated nonvolatile storage.
#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "isolated_nonvolatile_storage_read_write",
    requires: &[
        Requirement::Uart,
        Requirement::IsolatedNonvolatileStorageDriver,
    ],
    apps: &[App::LibtockCExample(
        "tests/isolated_nonvolatile_storage/invs_read_write",
    )],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[&Expect("All tests succeeded")],
};
