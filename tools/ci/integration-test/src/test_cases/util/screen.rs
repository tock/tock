// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use crate::boards::Timing;
use crate::test_cases::Ctx;
use crate::test_cases::steps::Step;
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::time::Duration;

/// Step which captures the screen, and checks that its SHA-256 hash is the
/// given one (in hexadecimal).
pub struct ScreenCaptureSha256(pub &'static str);

impl Step for ScreenCaptureSha256 {
    fn cost(&self, _: &Timing) -> Duration {
        // Capturing the screen is not charged:
        Duration::ZERO
    }

    fn run(&self, ctx: &mut Ctx) -> Result<()> {
        let hash = format!("{:x}", Sha256::digest(ctx.dut().screen_capture()?));
        ensure!(
            hash == self.0,
            "unexpected screen capture (got: SHA-256 {hash})"
        );
        Ok(())
    }
}
