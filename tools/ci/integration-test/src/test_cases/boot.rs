// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

use super::steps::Within;
use super::{Requirement, TESTS, TestCase};
use std::time::Duration;

/// Check that the kernel boots without any apps, and prints its boot messages.
#[linkme::distributed_slice(TESTS)]
static TEST: TestCase = TestCase {
    id: "boot",
    requires: &[Requirement::Uart],
    apps: &[],
    build_only_apps: &[],
    known_broken: &[],
    steps: &[&Within(Duration::from_secs(10), |ctx| {
        // Different boards have different messages they print just before
        // entering the kernel's main loop:
        let messages: &[&str] = match ctx.board().name {
            "an385_qemu" => &[
                "QEMU MPS2 AN385 (Cortex-M3) initialization complete.",
                "Entering main loop.",
            ],
            "an386_qemu" => &[
                "QEMU MPS2 AN386 (Cortex-M4) initialization complete.",
                "Entering main loop.",
            ],
            "earlgrey_cw310_qemu" => &["OpenTitan initialisation complete.", "Entering main loop"],
            "hifive1_qemu" => &["HiFive1 initialization complete.", "Entering main loop."],
            "qemu_rv32_virt" => &[
                "QEMU RISC-V 32-bit \"virt\" machine, initialization complete.",
                "Entering main loop.",
            ],
            _ => &["Entering main loop"],
        };

        for message in messages {
            ctx.expect(message)?;
        }

        Ok(())
    })],
};
