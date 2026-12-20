// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Test steps.
//!
//! A test consists of [`Step`]s, which are executed in order. The cost of a
//! step ([`Step::cost`]) is the longest time it may take on a board when all of
//! its waits time out. It is computed from the board's [`Timing`].
//!
//! Each step is bounded by its own cost, and there is no overall deadline. Time
//! spent on the host between steps is not accounted for.

use super::runner::Ctx;
use crate::boards::Timing;
use anyhow::Result;
use std::time::Duration;

/// A step of a test.
pub trait Step: Sync {
    /// Return the longest time this step may take on a board with `timing`.
    fn cost(&self, timing: &Timing) -> Duration;

    /// Run the step.
    fn run(&self, ctx: &mut Ctx) -> Result<()>;
}

/// Step which waits for the given text on the console.
pub struct Expect(pub &'static str);

impl Step for Expect {
    fn cost(&self, timing: &Timing) -> Duration {
        timing.expect
    }

    fn run(&self, ctx: &mut Ctx) -> Result<()> {
        ctx.expect(self.0).map(drop)
    }
}
