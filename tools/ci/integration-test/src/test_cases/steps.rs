// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Test steps.
//!
//! A test consists of [`Step`]s, which are executed in order. The cost of a
//! step ([`Step::cost`]) is the longest time it may take on a board when all of
//! its waits time out. It is computed from the board's [`Timing`].
//!
//! [`Within`] runs procedural code. To calculate the overall test time,
//! this declares its cost as a fixed budget. Each primitive the code calls
//! charges its cost on the board against this budget before it runs, and fails
//! the test if the budget does not cover it. The charged cost only depends on
//! the board and the path the code takes. Thus, a budget which is too short
//! fails every run on a board that takes this path, independent of the speed of
//! the device.
//!
//! Steps which are specific to some tests are defined next to the helpers they
//! use, in `util/`.

use super::runner::{Ctx, typing_time};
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

/// Step which types the given text on the console.
pub struct Send(pub &'static str);

impl Step for Send {
    fn cost(&self, _: &Timing) -> Duration {
        typing_time(self.0)
    }

    fn run(&self, ctx: &mut Ctx) -> Result<()> {
        ctx.send(self.0)
    }
}

/// Step which sleeps for the given duration.
pub struct Sleep(pub Duration);

impl Step for Sleep {
    fn cost(&self, _: &Timing) -> Duration {
        self.0
    }

    fn run(&self, ctx: &mut Ctx) -> Result<()> {
        ctx.sleep(self.0)
    }
}

/// Step which runs procedural code, which may charge up to the given budget.
pub struct Within(pub Duration, pub fn(&mut Ctx) -> Result<()>);

impl Step for Within {
    fn cost(&self, _: &Timing) -> Duration {
        self.0
    }

    fn run(&self, ctx: &mut Ctx) -> Result<()> {
        ctx.budget = Some(self.0);
        let result = (self.1)(ctx);
        ctx.budget = None;
        result
    }
}
