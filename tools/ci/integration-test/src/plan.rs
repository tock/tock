// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use crate::boards::Board;
use crate::test_cases::{App, TESTS, TestCase};
use anyhow::{Context, Result, anyhow, bail, ensure};
use fs_err as fs;
use log::info;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(clap::Args)]
pub struct Args {
    #[command(flatten)]
    selection: Selection,
    #[arg(long)]
    out: PathBuf,
}

impl Args {
    /// Compute a plan for the selected tests and write it to `out`.
    pub fn run(self) -> Result<()> {
        let plan = Plan::compute(&self.selection)?;
        info!("{}", plan.summary().trim_end());
        let json = serde_json::to_string_pretty(&plan).unwrap();
        fs::write(&self.out, json)?;
        info!("wrote {}", self.out.display());
        Ok(())
    }
}

/// A plan is a set of tests and all of the artifacts required by them.
#[derive(Serialize, Deserialize)]
pub struct Plan {
    /// Artifacts to build, by label.
    pub artifacts: BTreeMap<String, BuildSpec>,
    pub tests: Vec<PlannedTest>,
    /// Selected tests which are known to be broken on their board (see
    /// [`TestCase::known_broken`]), and are left out.
    pub known_broken: Vec<KnownBrokenTest>,
}

/// A test, planned on a specific board.
#[derive(Clone, Serialize, Deserialize)]
pub struct PlannedTest {
    #[serde(with = "crate::test_cases::by_id")]
    pub test: &'static TestCase,
    #[serde(with = "crate::boards::by_name")]
    pub board: &'static Board,
    /// Label of the kernel artifact.
    pub kernel: String,
    /// Labels of all app artifacts the test uses (both [`TestCase::apps`] and
    /// [`TestCase::build_only_apps`]).
    pub apps: BTreeSet<String>,
}

impl PlannedTest {
    /// Return the id of the planned test, in the form `<test>@<board>`.
    pub fn id(&self) -> String {
        format!("{}@{}", self.test.id, self.board)
    }
}

/// A test which is known to be broken on a board (see
/// [`TestCase::known_broken`]).
#[derive(Clone, Serialize, Deserialize)]
pub struct KnownBrokenTest {
    #[serde(with = "crate::test_cases::by_id")]
    pub test: &'static TestCase,
    #[serde(with = "crate::boards::by_name")]
    pub board: &'static Board,
    /// Why the test is broken on the board.
    pub reason: String,
}

impl KnownBrokenTest {
    /// Return the id of the test on the board, in the form `<test>@<board>`.
    pub fn id(&self) -> String {
        format!("{}@{}", self.test.id, self.board)
    }
}

/// Specification of how to build an artifact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum BuildSpec {
    TockKernel {
        #[serde(with = "crate::boards::by_name")]
        board: &'static Board,
    },
    /// libtock-c example app, built as a TAB.
    LibtockCApp {
        /// Path of the app under libtock-c's `examples/`.
        name: String,
        /// libtock-c `TOCK_TARGETS` to build the app for.
        ///
        /// `BTreeSet` which is implicitly sorted and unique, to deduplicate
        /// identical app build specs.
        libtock_c_targets: BTreeSet<String>,
    },
}

impl BuildSpec {
    /// Return the spec to build `app` for `board`.
    pub fn for_app(app: &App, board: &Board) -> BuildSpec {
        match app {
            App::LibtockCExample(name) => BuildSpec::LibtockCApp {
                name: name.to_string(),
                libtock_c_targets: board
                    .libtock_c_targets
                    .iter()
                    .map(|t| t.to_string())
                    .collect(),
            },
        }
    }

    /// Return the file name of the artifact with `label` built from this spec.
    pub fn file_name(&self, label: &str) -> String {
        let extension = match self {
            BuildSpec::TockKernel { .. } => "bin",
            BuildSpec::LibtockCApp { .. } => "tab",
        };
        format!("{label}.{extension}")
    }

    /// Compute the label of the artifact built from this spec.
    ///
    /// The label consists of a readable name and the first 8 hex digits of the
    /// SHA-256 hash of the spec's JSON. Thus, identical specs map to the same
    /// label, and different specs sharing a readable name receive different
    /// labels.
    pub fn label(&self) -> String {
        let name = match self {
            BuildSpec::TockKernel { board } => format!("tock-kernel-{board}"),
            BuildSpec::LibtockCApp { name, .. } => format!("libtock-c-app-{name}"),
        };

        // Make sure we're producing valid file names:
        let name: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();

        let json = serde_json::to_vec(self).unwrap();
        let hash = format!("{:x}", Sha256::digest(&json));

        format!("{name}-{}", &hash[..8])
    }
}

impl Plan {
    /// Read the plan at `path`.
    pub fn load(path: &Path) -> Result<Plan> {
        let text = fs::read_to_string(path)?;
        serde_json::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))
    }

    /// Return the path of the artifact with `label` in the artifact directory
    /// `dir`.
    pub fn artifact_path(&self, dir: &Path, label: &str) -> PathBuf {
        dir.join(self.artifacts[label].file_name(label))
    }

    /// Compute a plan for the tests selected by `selection`.
    pub fn compute(selection: &Selection) -> Result<Plan> {
        // This plans the known-broken tests too, which `select` leaves out
        // unless they are selected by their exact id:
        let mut plan = Plan {
            artifacts: BTreeMap::new(),
            tests: Vec::new(),
            known_broken: Vec::new(),
        };
        for test in TESTS {
            for board in test.boards() {
                let kernel = plan.add_artifact(BuildSpec::TockKernel { board });
                let apps = test
                    .apps
                    .iter()
                    .chain(test.build_only_apps)
                    .map(|app| plan.add_artifact(BuildSpec::for_app(app, board)))
                    .collect();
                plan.tests.push(PlannedTest {
                    test,
                    board,
                    kernel,
                    apps,
                });
            }
        }

        // The order of `TESTS` and `BOARDS` depends on the linker. Sort the
        // planned tests, such that a plan does not depend on link order:
        plan.tests.sort_by_key(|t| (t.test.id, t.board.name));

        plan.select(selection)
    }

    /// Add an artifact from `spec`, returning its label.
    ///
    /// This implicitly deduplicates identical artifacts shared among tests in a
    /// plan.
    fn add_artifact(&mut self, spec: BuildSpec) -> String {
        let label = spec.label();
        let existing = self
            .artifacts
            .entry(label.clone())
            .or_insert_with(|| spec.clone());
        assert_eq!(*existing, spec, "artifact label {label:?} collides");
        label
    }

    /// Filter tests and artifacts by `selection`.
    ///
    /// A test known to be broken on a board is only kept if requested
    /// explicitly (i.e., through `<test>@<board>`). Otherwise, it moves to
    /// [`Plan::known_broken`].
    pub fn select(mut self, selection: &Selection) -> Result<Plan> {
        for selector in &selection.tests {
            self.check_matches(selector)?;
        }

        let (tests, broken) = self
            .tests
            .into_iter()
            .filter(|t| selection.matches(t.test, t.board))
            .partition(|t| {
                t.test.known_broken_reason(t.board).is_none()
                    || selection
                        .tests
                        .iter()
                        .any(|s| s.is_exactly(t.test, t.board))
            });
        self.tests = tests;

        self.known_broken
            .retain(|k| selection.matches(k.test, k.board));
        self.known_broken
            .extend(broken.into_iter().map(|t: PlannedTest| {
                KnownBrokenTest {
                    test: t.test,
                    board: t.board,
                    reason: t
                        .test
                        .known_broken_reason(t.board)
                        .unwrap_or_default()
                        .to_string(),
                }
            }));
        self.known_broken.sort_by_key(|k| (k.test.id, k.board.name));

        let used: HashSet<&String> = self
            .tests
            .iter()
            .flat_map(|t| std::iter::once(&t.kernel).chain(&t.apps))
            .collect();
        self.artifacts.retain(|label, _| used.contains(label));
        Ok(self)
    }

    /// Check that `selector` matches a planned test which is not known to be
    /// broken (or specifies a single test+board). Otherwise, return an error
    /// which explains why the selected tests cannot run.
    fn check_matches(&self, selector: &Selector) -> Result<()> {
        let (broken, working): (Vec<&PlannedTest>, Vec<&PlannedTest>) = self
            .tests
            .iter()
            .filter(|t| selector.matches(t.test, t.board))
            .partition(|t| t.test.known_broken_reason(t.board).is_some());
        if !working.is_empty() || broken.iter().any(|t| selector.is_exactly(t.test, t.board)) {
            return Ok(());
        }

        let broken: Vec<String> = broken
            .iter()
            .map(|t| {
                let reason = t.test.known_broken_reason(t.board).unwrap_or_default();
                format!("{} ({reason})", t.id())
            })
            .chain(
                self.known_broken
                    .iter()
                    .filter(|k| selector.matches(k.test, k.board))
                    .map(|k| format!("{} ({})", k.id(), k.reason)),
            )
            .collect();
        ensure!(
            broken.is_empty(),
            "--test {selector} matches only tests which are known to be broken: {}",
            broken.join(", ")
        );

        match (selector.test, selector.board) {
            (Some(test), Some(board)) => match test.why_not_on(board) {
                Some(reason) => bail!("--test {selector} cannot run: {reason}"),
                None => bail!("--test {selector} is not in the plan"),
            },
            _ => bail!("--test {selector} matches no planned test"),
        }
    }

    /// Return a human-readable summary of the plan.
    ///
    /// It lists the number of artifacts to build, and the tests on each board
    /// along with their combined worst-case duration.
    pub fn summary(&self) -> String {
        let kernels = self
            .artifacts
            .values()
            .filter(|spec| matches!(spec, BuildSpec::TockKernel { .. }))
            .count();

        let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });

        let mut out = format!(
            "{}, using {} and {}\n",
            count(self.tests.len(), "test"),
            count(kernels, "kernel"),
            count(self.artifacts.len() - kernels, "app")
        );

        let mut by_board: BTreeMap<&str, (Vec<&str>, Duration)> = BTreeMap::new();

        for t in &self.tests {
            let (tests, worst_case) = by_board.entry(t.board.name).or_default();
            tests.push(t.test.id);
            *worst_case += t.test.worst_case(t.board);
        }

        for (board, (tests, worst_case)) in by_board {
            out += &format!(
                "  {board} ({}, up to {}s): {}\n",
                tests.len(),
                worst_case.as_millis().div_ceil(1000),
                tests.join(", ")
            );
        }

        for k in &self.known_broken {
            out += &format!("  known broken: {} ({})\n", k.id(), k.reason);
        }

        out
    }
}

/// Selection of planned tests.
///
/// A test is selected if any selector in `tests` matches it. An empty `tests`
/// selects all tests.
#[derive(Default, clap::Args)]
pub struct Selection {
    /// Select tests by `<test>@<board>` (`alltests` and `allboards` match any).
    /// May be repeated.
    #[arg(long = "test", value_name = "TEST@BOARD")]
    pub tests: Vec<Selector>,
}

impl Selection {
    /// Check if this selection includes `test` on `board`.
    fn matches(&self, test: &TestCase, board: &Board) -> bool {
        self.tests.is_empty() || self.tests.iter().any(|s| s.matches(test, board))
    }
}

/// A single `--test` selector, which matches one or all tests on one or all
/// boards.
#[derive(Clone)]
pub struct Selector {
    /// Selected test, or `None` to select all tests.
    pub test: Option<&'static TestCase>,
    /// Selected board, or `None` to select all boards.
    pub board: Option<&'static Board>,
}

impl Selector {
    /// Check if this selector names `test` on `board` exactly, as
    /// `<test>@<board>`.
    fn is_exactly(&self, test: &TestCase, board: &Board) -> bool {
        self.test.is_some_and(|t| t.id == test.id) && self.board.is_some_and(|b| b == board)
    }

    /// Check if this selector matches `test` on `board`.
    fn matches(&self, test: &TestCase, board: &Board) -> bool {
        self.test.is_none_or(|t| t.id == test.id) && self.board.is_none_or(|b| b == board)
    }
}

impl std::str::FromStr for Selector {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let (test, board) = s.split_once('@').ok_or_else(|| {
            anyhow!(
                "expected `<test>@<board>` (<test> can be `alltests`, \
                 <board> can be `allboards` (e.g. `{s}@allboards`)"
            )
        })?;
        let test = match test {
            "alltests" => None,
            _ => Some(TestCase::from_id(test)?),
        };
        let board = match board {
            "allboards" => None,
            _ => Some(Board::from_name(board)?),
        };
        Ok(Selector { test, board })
    }
}

impl std::fmt::Display for Selector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let test = self.test.map_or("alltests", |t| t.id);
        let board = self.board.map_or("allboards", |b| b.name);
        write!(f, "{test}@{board}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn select(selectors: &[&str]) -> Vec<String> {
        let selection = Selection {
            tests: selectors.iter().map(|s| s.parse().unwrap()).collect(),
        };
        Plan::compute(&selection)
            .unwrap()
            .tests
            .iter()
            .map(PlannedTest::id)
            .collect()
    }

    #[test]
    fn selectors_are_cumulative() {
        assert_eq!(
            select(&["hello_world@hifive1_qemu", "hello_world@qemu_rv64_virt"]),
            ["hello_world@hifive1_qemu", "hello_world@qemu_rv64_virt"]
        );
        assert_eq!(
            select(&["boot@allboards"]).len(),
            crate::boards::BOARDS.len()
        );
        assert_eq!(select(&[]).len(), select(&["alltests@allboards"]).len());
    }

    #[test]
    fn selectors_must_match_a_test() {
        let empty = Plan {
            artifacts: BTreeMap::new(),
            tests: Vec::new(),
            known_broken: Vec::new(),
        };
        let selection = Selection {
            tests: vec!["hello_world@allboards".parse().unwrap()],
        };
        let error = empty.select(&selection).err().unwrap();
        assert!(
            error.to_string().contains("matches no planned test"),
            "{error}"
        );
    }

    #[test]
    fn known_broken_tests_are_left_out_with_their_reason() {
        let plan = Plan::compute(&Selection::default()).unwrap();
        let id = "lua_hello@qemu_rv64_virt";
        assert!(plan.tests.iter().all(|t| t.id() != id));
        let broken = plan.known_broken.iter().find(|k| k.id() == id).unwrap();
        assert!(!broken.reason.is_empty());
        // Selecting other tests also leaves it out of the known-broken tests:
        let plan = Plan::compute(&Selection {
            tests: vec!["hello_world@allboards".parse().unwrap()],
        })
        .unwrap();
        assert!(plan.known_broken.is_empty());
    }

    #[test]
    fn known_broken_tests_run_when_selected_exactly() {
        let plan = Plan::compute(&Selection {
            tests: vec!["lua_hello@qemu_rv64_virt".parse().unwrap()],
        })
        .unwrap();
        let ids: Vec<String> = plan.tests.iter().map(PlannedTest::id).collect();
        assert_eq!(ids, ["lua_hello@qemu_rv64_virt"]);
        assert!(plan.known_broken.is_empty());
    }

    #[test]
    fn selecting_a_test_a_board_cannot_run_names_the_reason() {
        let error = |selector: &str| {
            let selection = Selection {
                tests: vec![selector.parse().unwrap()],
            };
            Plan::compute(&selection).err().unwrap().to_string()
        };
        let missing = error("ipc_rot13@hifive1_qemu");
        assert!(missing.contains("does not provide IpcDriver"), "{missing}");
        let limited = error("stack_size_test02@hifive1_qemu");
        assert!(limited.contains("does not support the test"), "{limited}");
    }

    #[test]
    fn selectors_need_a_known_test_and_board() {
        assert!("hello_world".parse::<Selector>().is_err());
        assert!("no_such_test@allboards".parse::<Selector>().is_err());
        assert!("hello_world@no_such_board".parse::<Selector>().is_err());
        assert_eq!(
            "alltests@allboards"
                .parse::<Selector>()
                .unwrap()
                .to_string(),
            "alltests@allboards"
        );
    }
}
