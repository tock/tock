// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

mod runner;
mod steps;
mod util;

// Test definitions in modules:
mod app_loader_ymodem;
mod boot;
mod button_print;
mod c_hello_and_printf_long;
mod console;
mod exit;
mod hello_loop;
mod hello_world;
mod hello_world_process_console;
mod ipc_rot13;
mod isolated_nonvolatile_storage;
mod led_odd;
mod led_odd_tock_logo;
mod lua_hello;
mod malloc_test01;
mod malloc_test02;
mod printf_long;
mod process_console_hardfault;
mod process_console_help;
mod process_console_list;
mod process_console_restart;
mod process_console_stop_start;
mod restart;
mod rng;
mod sha256;
mod stack_size_test01;
mod stack_size_test02;
mod syscall_return;
mod tock_logo;
mod unexpected_rx;

pub use runner::{Ctx, TestOutcome, run};
use steps::Step;

use crate::boards::{BOARDS, Board};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Collection of tests run by this end-to-end harness.
#[linkme::distributed_slice]
pub static TESTS: [TestCase];

/// Tests of [`TESTS`] by their id.
///
/// Panics on first use if two tests share an id.
static TESTS_BY_ID: LazyLock<HashMap<&'static str, &'static TestCase>> = LazyLock::new(|| {
    let mut tests = HashMap::new();
    for test in TESTS {
        if tests.insert(test.id, test).is_some() {
            panic!("test id {:?} is used twice", test.id);
        }
    }
    tests
});

/// Resource a test requires a board to provide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    /// The board has a console.
    Uart,
    /// The board has a screen and supports screen-captures through
    /// [`Dut::screen_capture`](crate::boards::Dut::screen_capture).
    ScreenCapture,
    /// The board has a VirtIO keyboard.
    ///
    /// The test can send key events through
    /// [`Qemu::send_key_event`](crate::boards::families::qemu::Qemu::send_key_event).
    VirtioKeyboard,
    /// The board has a second UART.
    ///
    /// The test can access it through
    /// [`Qemu::second_uart`](crate::boards::families::qemu::Qemu::second_uart).
    SecondUart,
    /// The kernel runs a process console on its console UART.
    ProcessConsole,
    /// The kernel has the IPC driver.
    IpcDriver,
    /// The kernel has the SHA-256 driver.
    ShaDriver,
    /// The kernel has the syscall-return test driver of the `test-ci`
    /// configurations.
    SyscallReturnTestDriver,
    /// The kernel has the isolated nonvolatile storage driver.
    IsolatedNonvolatileStorageDriver,
}

impl Requirement {
    /// Return a short description of this requirement.
    pub fn describe(&self) -> &'static str {
        match self {
            Requirement::Uart => "console",
            Requirement::ScreenCapture => "ScreenCapture",
            Requirement::VirtioKeyboard => "VirtioKeyboard",
            Requirement::SecondUart => "SecondUart",
            Requirement::ProcessConsole => "ProcessConsole",
            Requirement::IpcDriver => "IpcDriver",
            Requirement::ShaDriver => "ShaDriver",
            Requirement::SyscallReturnTestDriver => "SyscallReturnTestDriver",
            Requirement::IsolatedNonvolatileStorageDriver => "IsolatedNonvolatileStorageDriver",
        }
    }
}

/// App specification.
///
/// This describes and identifies Tock apps that are used by test cases, either
/// pre-installed or pre-built and available to be installed during the test.
/// This can be used to generate a [`BuildSpec`](crate::plan::BuildSpec) which
/// describes how to build an app for a given board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    /// libtock-c app (a path under libtock-c's `examples/` dir)
    LibtockCExample(&'static str),
}

/// A test, which is planned on every board that provides all of its
/// requirements.
pub struct TestCase {
    /// Unique name of the test.
    pub id: &'static str,
    /// Requirements on the DUTs that this test case can operate on.
    pub requires: &'static [Requirement],
    /// Apps to install before the test runs.
    pub apps: &'static [App],
    /// Apps which are only built but not installed (e.g., to test dynamic app
    /// loading). Tests get their TABs from [`Ctx::tab`].
    pub build_only_apps: &'static [App],
    /// Boards on which the test is known to fail (e.g., because of a kernel bug
    /// which is yet to be fixed), along with a reason.
    ///
    /// Test selections with wildcards leave these tests out; `run` reports them
    /// as known broken. These tests can still be run explicitly by selecting
    /// them using a fully-qualified test+board selector (`<test>@<board>`).
    /// This can be used to, e.g., test whether a fix works.
    ///
    /// This should only be used for bugs. If a board can't run a test for some
    /// other reason (e.g., not enough flash / RAM, missing hardware, etc.) this
    /// should be reflected either in a missing requirement that isn't satisfied
    /// by the board, or using the board's
    /// [`check_test_unsupported`](Board::check_test_unsupported).
    pub known_broken: &'static [(&'static Board, &'static str)],
    /// Steps of the test, which are executed in order.
    pub steps: &'static [&'static dyn Step],
}

impl TestCase {
    /// Look up a test in [`TESTS`] by its id.
    ///
    /// Returns an error if no test with this id exists.
    pub fn from_id(id: &str) -> anyhow::Result<&'static TestCase> {
        TESTS_BY_ID
            .get(id)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("unknown test {id:?}"))
    }

    /// Return the boards which can run this test.
    ///
    /// This includes the boards on which the test is known to be broken.
    pub fn boards(&self) -> impl Iterator<Item = &'static Board> + '_ {
        BOARDS
            .iter()
            .filter(|board| self.why_not_on(board).is_none())
    }

    /// Return why `board` cannot run this test, or `None` if it can.
    pub fn why_not_on(&self, board: &Board) -> Option<String> {
        let mut missing: Vec<&str> = self
            .requires
            .iter()
            .filter(|r| !board.meets_requirements.contains(r))
            .map(Requirement::describe)
            .collect();
        if !missing.is_empty() {
            missing.sort();
            missing.dedup();
            return Some(format!("{board} does not provide {}", missing.join(", ")));
        }
        (board.check_test_unsupported)(self)
            .err()
            .map(|reason| format!("{board} does not support the test: {reason}"))
    }

    /// Return the longest time the test may take on `board`. This includes
    /// flashing and booting the board.
    pub fn worst_case(&self, board: &Board) -> std::time::Duration {
        let timing = &board.timing;
        let steps: std::time::Duration = self.steps.iter().map(|s| s.cost(timing)).sum();
        timing.flash + timing.boot + steps
    }

    /// Return the reason this test is known to be broken on `board`, if it is.
    pub fn known_broken_reason(&self, board: &Board) -> Option<&'static str> {
        self.known_broken
            .iter()
            .find(|(b, _)| *b == board)
            .map(|(_, reason)| *reason)
    }
}

/// Serialization of a `&'static TestCase` as its [`id`](TestCase::id), for use
/// with `#[serde(with = "crate::test_cases::by_id")]`.
pub mod by_id {
    use super::TestCase;
    use serde::{Deserialize, Deserializer, Serializer};
    use std::borrow::Cow;

    pub fn serialize<S: Serializer>(test: &&'static TestCase, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(test.id)
    }

    /// Deserialize a test id and look up the test in [`TESTS`](super::TESTS).
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<&'static TestCase, D::Error> {
        let id = Cow::<'de, str>::deserialize(d)?;
        TestCase::from_id(&id).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::{BOARDS, LazyLock, TESTS, TESTS_BY_ID, TestCase};
    use crate::boards::qemu_rv64_virt::QEMU_RV64_VIRT;

    /// A file in `test_cases/` which is not declared as a module is not
    /// compiled, and its tests would silently be missing from [`TESTS`].
    #[test]
    fn every_test_file_is_a_module() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/test_cases");
        let mod_rs = include_str!("mod.rs");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap();
            if name != "mod" {
                assert!(
                    mod_rs.lines().any(|l| l.ends_with(&format!("mod {name};"))),
                    "{name}.rs is not declared as a module in test_cases/mod.rs"
                );
            }
        }
    }

    #[test]
    fn boards_follow_from_requirements() {
        let boards = |id: &str| -> Vec<&str> {
            let tc = TestCase::from_id(id).unwrap();
            let mut names: Vec<&str> = tc.boards().map(|b| b.name).collect();
            names.sort_unstable();
            names
        };
        assert_eq!(boards("led_odd"), ["qemu_rv64_virt"]);
        assert_eq!(boards("button_print"), ["qemu_rv64_virt"]);
        assert_eq!(boards("sha256"), ["qemu_rv32_virt"]);
        assert_eq!(boards("hello_world").len(), BOARDS.len());
        assert_eq!(boards("ipc_rot13"), ["qemu_rv32_virt", "qemu_rv64_virt"]);
        // hifive1_qemu supports only tests with one app:
        assert!(!boards("c_hello_and_printf_long").contains(&"hifive1_qemu"));
        assert!(boards("printf_long").contains(&"hifive1_qemu"));
    }

    #[test]
    fn test_ids_are_unique() {
        LazyLock::force(&TESTS_BY_ID);
    }

    #[test]
    fn known_broken_boards_are_boards_of_the_test() {
        for tc in TESTS {
            for (board, _) in tc.known_broken {
                assert!(tc.boards().any(|b| b == *board), "{}", tc.id);
            }
        }
    }

    #[test]
    fn worst_cases_include_flashing_and_booting() {
        let hello = TestCase::from_id("hello_world").unwrap();
        let timing = &QEMU_RV64_VIRT.timing;
        assert_eq!(
            hello.worst_case(&QEMU_RV64_VIRT),
            timing.flash + timing.boot + timing.expect
        );
    }
}
