// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Expect;
use super::{App, Requirement, TESTS, TestCase};

/// Check that all variants of syscall return values are encoded by the kernel
/// and decoded by libtock-c correctly.
#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "syscall_return",
    requires: &[Requirement::Uart, Requirement::SyscallReturnTestDriver],
    apps: &[App::LibtockCExample("tests/syscall-return")],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[&Expect("All tests succeeded")],
};
