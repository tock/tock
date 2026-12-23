// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Execution of a test's [`Step`](super::steps::Step)s on a board.

use super::{App, Requirement, TestCase};
use crate::boards::{Board, Dut, Timing, Uart};
use anyhow::{Context, Result, anyhow, bail, ensure};
use log::info;
use serde::Serialize;
use std::any::{Any, type_name};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Delay after each byte typed on the console. Consoles may drop input which
/// arrives faster than they process it.
const TYPING_DELAY: Duration = Duration::from_millis(10);

/// Return the time it takes to type `text` on the console.
pub(super) fn typing_time(text: &str) -> Duration {
    TYPING_DELAY * text.len() as u32
}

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
    dut: &mut (dyn Dut + 'static),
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
        budget: None,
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
    dut: &'a mut (dyn Dut + 'static),
    requires: &'static [Requirement],
    /// TABs of the apps of the test, installed or not.
    tabs: Vec<(App, PathBuf)>,
    timing: &'static Timing,
    /// Boot time which the test has not waited for yet. This time is added to
    /// the timeout of the next wait.
    boot: Duration,
    /// Budget remaining for the running [`Within`](super::steps::Within) step,
    /// if any.
    pub(super) budget: Option<Duration>,
}

impl Ctx<'_> {
    /// Charge `time` against the budget of the running `Within` step.
    ///
    /// Code of a `Within` step must charge the time it spends by itself (e.g.,
    /// to transfer a file), before spending it.
    pub fn charge(&mut self, time: Duration) -> Result<()> {
        // This logic is over-engineered right now, but is used to calculate
        // hardware reservations once Treadmill support lands.
        //
        // If not in a `Within` step, we don't need to charge anything; the
        // timing costs are statically known.
        let Some(budget) = &mut self.budget else {
            return Ok(());
        };

        match budget.checked_sub(time) {
            Some(left) => {
                *budget = left;
                Ok(())
            }
            None => bail!(
                "Within budget too short on {}: needs {time:?} more, {budget:?} left",
                self.dut.board()
            ),
        }
    }

    /// Return the device the test runs on, for direct access to it.
    ///
    /// Time spent in its methods is not charged.
    pub fn dut(&mut self) -> &mut dyn Dut {
        self.dut
    }

    /// Return the backend of the board as its concrete type `T`.
    ///
    /// This allows tests to specialize over the particular board backend (e.g.,
    /// a test can send keypresses via a QEMU VirtIO keyboard, which is a
    /// QEMU-specific interface).
    pub fn backend<T: Dut>(&mut self) -> Result<&mut T> {
        let board = self.board();
        let dut: &mut dyn Any = self.dut;
        dut.downcast_mut()
            .with_context(|| format!("the backend of {board} is not {}", type_name::<T>()))
    }

    /// Return the board the test runs on.
    pub fn board(&self) -> &'static Board {
        self.dut.board()
    }

    /// Return the TAB of `app`, one of [`TestCase::apps`] or
    /// [`TestCase::build_only_apps`].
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
        self.charge(self.timing.expect)?;
        // Only the first wait includes the boot time, matching
        // `TestCase::worst_case`. Taking it resets `self.boot` to zero for
        // all later waits.
        let timeout = self.timing.expect + mem::take(&mut self.boot);
        self.uart()?.wait_for(needle, timeout)
    }

    /// Type `text` on the console.
    pub fn send(&mut self, text: &str) -> Result<()> {
        self.charge(typing_time(text))?;
        self.uart()?.write_slowly(text.as_bytes(), TYPING_DELAY)
    }

    /// Sleep for `duration`.
    pub fn sleep(&mut self, duration: Duration) -> Result<()> {
        self.charge(duration)?;
        std::thread::sleep(duration);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boards::Board;
    use crate::boards::helpers::console_buffer::ConsoleBuffer;
    use crate::boards::qemu_rv64_virt::QEMU_RV64_VIRT;
    use crate::test_cases::steps::{Expect, Send, Sleep, Step, Within};

    /// Mock board with `output` pending on its console.
    struct Console {
        output: ConsoleBuffer,
    }

    impl Uart for Console {
        fn send(&mut self, _: &[u8]) -> Result<()> {
            Ok(())
        }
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
    fn costs_add_up() {
        const STEPS: &[&dyn Step] = &[
            &Expect("a"),
            &Send("ab"),
            &Sleep(Duration::from_secs(1)),
            &Expect("b"),
            &Within(Duration::from_secs(7), |_| Ok(())),
        ];
        let t = timing();
        assert_eq!(
            STEPS.iter().map(|step| step.cost(t)).sum::<Duration>(),
            2 * t.expect + Duration::from_millis(20) + Duration::from_secs(8)
        );
    }

    #[test]
    fn within_charges_its_budget() {
        const STEPS: &[&dyn Step] = &[&Within(Duration::from_secs(4), |ctx| {
            ctx.send("ab")?;
            ctx.expect("a")?;
            ctx.expect("b").map(drop)
        })];
        let expect = timing().expect;
        let left = Duration::from_secs(4) - Duration::from_millis(20) - expect;
        assert_eq!(
            run_on("ab", &[Requirement::Uart], STEPS),
            failed(&format!(
                "Within budget too short on qemu_rv64_virt: needs {expect:?} more, {left:?} left"
            ))
        );
    }

    #[test]
    fn undeclared_resources_fail() {
        assert_eq!(
            run_on("a", &[], &[&Expect("a")]),
            failed("test used the console without requiring `Uart`")
        );
    }
}
