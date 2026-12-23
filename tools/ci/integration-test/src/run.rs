// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use crate::plan::{BuildSpec, Plan, Selection};
use crate::prebuild::{self, BuildArgs};
use crate::test_cases::{App, TestOutcome};
use anyhow::{Result, bail, ensure};
use fs_err as fs;
use log::{info, warn};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

#[derive(clap::Args)]
pub struct Args {
    /// Plan to run (computed from `--test` if omitted)
    #[arg(long)]
    plan: Option<PathBuf>,
    /// Tock repository to build the kernels and run the virtual boards in
    #[arg(long)]
    tock: PathBuf,
    /// Directory of prebuilt artifacts (built into the output directory if
    /// omitted)
    #[arg(long)]
    artifacts_dir: Option<PathBuf>,
    /// libtock-c repository to build the apps in (required to build the
    /// artifacts)
    #[arg(long, conflicts_with = "artifacts_dir")]
    libtock_c: Option<PathBuf>,
    /// Run only part of the plan
    #[command(flatten)]
    selection: Selection,
    /// Directory to write the results of the tests, their console transcripts
    /// and the built artifacts to
    #[arg(long)]
    out_dir: PathBuf,
}

/// File in the output directory which holds the results of the tests.
pub const RESULTS_FILE: &str = "results.json";
/// Directory in the output directory which holds each test's console
/// transcript.
pub const LOGS_DIR: &str = "logs";
/// Directory in the output directory which `run` builds the artifacts into,
/// if it is given no prebuilt artifacts.
const ARTIFACTS_DIR: &str = "artifacts";

/// Return the paths of the results file and the logs directory in `out_dir`.
///
/// This fails if either exists already, as the results and console transcripts
/// of a run would otherwise mix with those of an earlier run.
pub fn output_paths(out_dir: &Path) -> Result<(PathBuf, PathBuf)> {
    let results = out_dir.join(RESULTS_FILE);
    let logs = out_dir.join(LOGS_DIR);
    for path in [&results, &logs] {
        ensure!(!path.exists(), "{} already exists", path.display());
    }
    Ok((results, logs))
}

impl Args {
    /// Run the selected tests of a plan and write their reports to the output
    /// directory.
    ///
    /// This returns a failure exit code if any test failed.
    pub fn run(self) -> Result<ExitCode> {
        let plan = match &self.plan {
            Some(path) => Plan::load(path)?.select(&self.selection)?,
            None if self.selection.tests.is_empty() => bail!("either --plan or --test is required"),
            None => Plan::compute(&self.selection)?,
        };
        let (results, logs) = output_paths(&self.out_dir)?;
        let artifacts = match (self.artifacts_dir, self.libtock_c) {
            (Some(dir), _) => dir,
            (None, Some(libtock_c)) => {
                let tock = self.tock.clone();
                let build = BuildArgs {
                    tock,
                    libtock_c,
                    artifacts_dir: self.out_dir.join(ARTIFACTS_DIR),
                };
                prebuild::build(&plan, &build)?;
                build.artifacts_dir
            }
            (None, None) => bail!("either --artifacts-dir or --libtock-c is required"),
        };

        fs::create_dir_all(&logs)?;

        print_banner(&plan);
        let reports = run_tests(&plan, &artifacts, &self.tock, &logs);
        let json = serde_json::to_string_pretty(&reports).unwrap();
        fs::write(&results, json)?;
        println!("{}", summary(&reports));

        Ok(match reports.iter().any(|r| r.outcome.failed()) {
            true => ExitCode::FAILURE,
            false => ExitCode::SUCCESS,
        })
    }
}

#[derive(Serialize)]
struct TestReport {
    id: String,
    outcome: TestOutcome,
}

/// Summarize `reports`, with one line per test and overall statistics.
fn summary(reports: &[TestReport]) -> String {
    let mut reports: Vec<&TestReport> = reports.iter().collect();
    reports.sort_by_key(|r| r.outcome.failed());

    let mut out = String::new();
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for report in reports {
        let (status, reason) = match &report.outcome {
            TestOutcome::Passed => ("PASSED", ""),
            TestOutcome::Failed { reason } => ("FAILED", reason.as_str()),
            TestOutcome::InfraFailed { reason } => ("INFRA FAILED", reason.as_str()),
            TestOutcome::KnownBroken { reason } => ("KNOWN BROKEN", reason.as_str()),
        };

        out += &format!("{status:<12}  {}\n", report.id);
        for line in reason.lines() {
            out += &format!("    {line}\n");
        }

        match counts.iter_mut().find(|(s, _)| *s == status) {
            Some((_, count)) => *count += 1,
            None => counts.push((status, 1)),
        }
    }

    let counts: Vec<String> = counts
        .iter()
        .map(|(status, count)| format!("{count} {}", status.to_lowercase()))
        .collect();

    out + "\n" + &counts.join(", ")
}

fn run_tests(plan: &Plan, artifacts: &Path, tock: &Path, log_dir: &Path) -> Vec<TestReport> {
    let mut reports = Vec::new();

    for planned in &plan.tests {
        let id = planned.id();
        info!("=== {id} ===");
        let kernel = plan.artifact_path(artifacts, &planned.kernel);
        // `planned.apps` contains both installed and build-only apps, in no
        // particular order. Look them up separately, preserving the order of
        // each list:
        let tabs = |apps: &[App]| -> Vec<PathBuf> {
            apps.iter()
                .map(|app| BuildSpec::for_app(app, planned.board).label())
                .map(|label| plan.artifact_path(artifacts, &label))
                .collect()
        };
        let apps = tabs(planned.test.apps);
        let apps: Vec<&Path> = apps.iter().map(PathBuf::as_path).collect();
        let build_only_apps = tabs(planned.test.build_only_apps);
        let build_only_apps: Vec<&Path> = build_only_apps.iter().map(PathBuf::as_path).collect();

        let mut dut = (planned.board.open)(tock);
        let outcome =
            crate::test_cases::run(&mut *dut, planned.test, &kernel, &apps, &build_only_apps);
        if let Some(uart) = dut.uart() {
            write_log(log_dir, &id, uart.transcript());
        }
        if let Err(e) = dut.reset() {
            warn!("failed to reset {}: {e:#}", planned.board);
        }
        match &outcome {
            TestOutcome::Passed => info!("  PASSED"),
            TestOutcome::Failed { reason } => info!("  FAILED: {reason}"),
            TestOutcome::InfraFailed { reason } => info!("  FAILED (infrastructure): {reason}"),
            TestOutcome::KnownBroken { reason } => info!("  KNOWN BROKEN: {reason}"),
        }
        reports.push(TestReport { id, outcome });
    }

    for broken in &plan.known_broken {
        let id = broken.id();
        info!("=== {id} ===");
        info!("  KNOWN BROKEN: {}", broken.reason);
        let reason = broken.reason.clone();
        let outcome = TestOutcome::KnownBroken { reason };
        reports.push(TestReport { id, outcome });
    }

    reports
}

/// Write a test's console transcript to `<dir>/<id>.log`.
///
/// Failures are only logged as warnings, as the test's outcome does not depend
/// on the transcript.
fn write_log(dir: &Path, id: &str, transcript: &[u8]) {
    let path = dir.join(format!("{id}.log"));
    match fs::write(&path, transcript) {
        Ok(()) => info!("  console log: {}", path.display()),
        Err(e) => warn!("{e}"),
    }
}

/// Print a banner announcing the run and summarizing `plan`.
fn print_banner(plan: &Plan) {
    let rule = "=".repeat(72);
    info!("{rule}");
    info!(
        "tock-integration-test-harness {} run",
        env!("CARGO_PKG_VERSION")
    );
    info!(
        "  time:     {}",
        humantime::format_rfc3339_seconds(SystemTime::now())
    );
    for line in plan.summary().lines() {
        info!("  {line}");
    }
    info!("{rule}");
}

#[cfg(test)]
mod tests {
    use super::{TestReport, summary};
    use crate::plan::{Plan, Selection};
    use crate::test_cases::TestOutcome;

    #[test]
    fn summary_format_statistics() {
        let reason = format!("timed out, last output: {}", "long ".repeat(100));
        let failed = TestReport {
            id: "a@board".to_string(),
            outcome: TestOutcome::Failed {
                reason: reason.clone(),
            },
        };
        let passed = TestReport {
            id: "b@board".to_string(),
            outcome: TestOutcome::Passed,
        };
        assert_eq!(
            summary(&[failed, passed]),
            format!(
                "PASSED        b@board\n\
                 FAILED        a@board\n    {reason}\n\n\
                 1 passed, 1 failed"
            )
        );
    }

    /// Ensure that the lines listing the test / board name and outcome fit into
    /// 80 chars. We don't truncate errors, as that makes them easier to
    /// copy-paste.
    #[test]
    fn summary_80_char_limit() {
        let reports: Vec<TestReport> = Plan::compute(&Selection::default())
            .unwrap()
            .tests
            .iter()
            .map(|planned| TestReport {
                id: planned.id(),
                outcome: TestOutcome::Passed,
            })
            .collect();

        for line in summary(&reports).lines() {
            assert!(line.len() <= 80, "{line}");
        }
    }
}
