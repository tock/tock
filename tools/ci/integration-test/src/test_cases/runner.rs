// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Execution of a test's [`Step`](super::steps::Step)s on a board.

use super::{App, Requirement, TestCase};
use crate::boards::{Dut, Timing, Uart};
use anyhow::{Context, Result, anyhow, ensure};
use log::info;
use serde::Serialize;
use std::mem;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Return an error if the operation `what`, which started at `start`, took
/// longer than `bound`.
fn check_bound(what: &str, start: Instant, bound: Duration) -> Result<()> {
    let took = start.elapsed();
    ensure!(
        took <= bound,
        "{what} took {took:.1?}, longer than its {bound:?}"
    );
    Ok(())
}

/// Outcome of running a test.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "status")]
pub enum TestOutcome {
    Passed,
    /// The test failed with `reason`.
    Failed {
        reason: String,
    },
    /// The board or the test infrastructure failed with `reason` (e.g., when
    /// flashing exceeded [`Timing::flash`]).
    InfraFailed {
        reason: String,
    },
    /// The test is known to be broken on the board for `reason` (see
    /// [`TestCase::known_broken`]), so it did not run.
    KnownBroken {
        reason: String,
    },
}

impl TestOutcome {
    /// Check if the test or the infrastructure failed.
    pub fn failed(&self) -> bool {
        match self {
            TestOutcome::Failed { .. } | TestOutcome::InfraFailed { .. } => true,
            TestOutcome::Passed | TestOutcome::KnownBroken { .. } => false,
        }
    }
}

/// Flash `kernel` and `apps` onto `dut` and run the steps of `case`.
///
/// `apps` and `build_only_apps` are the TABs of [`TestCase::apps`] and
/// [`TestCase::build_only_apps`], in their order there. Flashing failures are
/// reported as infrastructure failures.
pub fn run(
    dut: &mut dyn Dut,
    case: &TestCase,
    kernel: &Path,
    apps: &[&Path],
    build_only_apps: &[&Path],
) -> TestOutcome {
    let timing = &dut.board().timing;
    let start = Instant::now();

    info!("  flashing...");
    let flashed = dut
        .flash(kernel, apps)
        .and_then(|()| check_bound("flashing", start, timing.flash));
    if let Err(e) = flashed {
        let reason = format!("{e:#}");
        return TestOutcome::InfraFailed { reason };
    }

    info!("  running test steps...");
    let mut ctx = Ctx {
        dut,
        requires: case.requires,
        tabs: case
            .apps
            .iter()
            .chain(case.build_only_apps)
            .copied()
            .zip(
                apps.iter()
                    .chain(build_only_apps)
                    .map(|tab| tab.to_path_buf()),
            )
            .collect(),
        timing,
        boot: timing.boot,
    };
    match case.steps.iter().try_for_each(|step| step.run(&mut ctx)) {
        Ok(()) => TestOutcome::Passed,
        Err(e) => TestOutcome::Failed {
            reason: format!("{e:#}"),
        },
    }
}

/// State of a running test, which is passed to [`Step::run`](super::steps::Step::run).
pub struct Ctx<'a> {
    dut: &'a mut dyn Dut,
    requires: &'static [Requirement],
    /// TABs of the apps of the test, installed or not.
    tabs: Vec<(App, PathBuf)>,
    timing: &'static Timing,
    /// Boot time which the test has not waited for yet. This time is added to
    /// the timeout of the next wait.
    boot: Duration,
}

impl Ctx<'_> {
    /// Return the TAB of `app`, one of [`TestCase::apps`] or
    /// [`TestCase::build_only_apps`].
    #[expect(dead_code, reason = "no test uses build-only apps yet")]
    pub fn tab(&self, app: App) -> Result<&Path> {
        self.tabs
            .iter()
            .find(|(a, _)| *a == app)
            .map(|(_, tab)| tab.as_path())
            .with_context(|| format!("{app:?} is no app of the test"))
    }

    fn uart(&mut self) -> Result<&mut dyn Uart> {
        ensure!(
            self.requires.contains(&Requirement::Uart),
            "test used the console without requiring `Uart`"
        );
        self.dut
            .uart()
            .ok_or_else(|| anyhow!("board has no console"))
    }

    /// Wait for `needle` on the console. This returns the output up to and
    /// including `needle`.
    pub fn expect(&mut self, needle: &str) -> Result<String> {
        // Only the first wait includes the boot time, matching
        // `TestCase::worst_case`. Taking it resets `self.boot` to zero for
        // all later waits.
        let timeout = self.timing.expect + mem::take(&mut self.boot);
        self.uart()?.wait_for(needle, timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::Board;
    use crate::boards::helpers::console_buffer::ConsoleBuffer;
    use crate::boards::qemu_rv64_virt::QEMU_RV64_VIRT;
    use crate::test_cases::steps::{Expect, Step};

    /// Mock board with `output` pending on its console.
    struct Console {
        output: ConsoleBuffer,
    }

    impl Uart for Console {
        fn receive_until(&mut self, needle: &str, _: Duration) -> Result<String> {
            self.output
                .take_through(needle)
                .ok_or_else(|| anyhow!("no {needle:?}"))
        }
        fn transcript(&mut self) -> &[u8] {
            self.output.transcript()
        }
    }

    impl Dut for Console {
        fn board(&self) -> &'static Board {
            &QEMU_RV64_VIRT
        }
        fn flash(&mut self, _: &Path, _: &[&Path]) -> Result<()> {
            Ok(())
        }
        fn reset(&mut self) -> Result<()> {
            Ok(())
        }
        fn uart(&mut self) -> Option<&mut dyn Uart> {
            Some(self)
        }
    }

    fn timing() -> &'static Timing {
        &QEMU_RV64_VIRT.timing
    }

    fn run_on(
        output: &str,
        requires: &'static [Requirement],
        steps: &'static [&'static dyn Step],
    ) -> TestOutcome {
        let case = TestCase {
            id: "test",
            requires,
            apps: &[],
            build_only_apps: &[],
            known_broken: &[],
            steps,
        };
        let mut console = Console {
            output: ConsoleBuffer::new(),
        };
        console.output.push(output.as_bytes());
        run(&mut console, &case, Path::new("kernel"), &[], &[])
    }

    fn failed(reason: &str) -> TestOutcome {
        TestOutcome::Failed {
            reason: reason.into(),
        }
    }

    #[test]
    fn expects_wait_for_their_text() {
        let requires = &[Requirement::Uart];
        assert_eq!(Expect("a").cost(timing()), timing().expect);
        assert_eq!(
            run_on("xay", requires, &[&Expect("a")]),
            TestOutcome::Passed
        );
        assert_eq!(run_on("b", requires, &[&Expect("a")]), failed("no \"a\""));
    }

    #[test]
    fn undeclared_resources_fail() {
        assert_eq!(
            run_on("a", &[], &[&Expect("a")]),
            failed("test used the console without requiring `Uart`")
        );
    }
}
