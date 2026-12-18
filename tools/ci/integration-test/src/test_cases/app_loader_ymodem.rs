// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Tests which load apps at runtime, by sending them to libtock-c's
//! `loader-ymodem` app over the board's second UART with the YMODEM protocol.

use super::steps::Within;
use super::util::dynamic_app_loading::YmodemTransfer;
use super::{App, Requirement, TESTS, TestCase};
use crate::boards::families::qemu::Qemu;
use std::time::Duration;

/// Load an app next to an installed one.
#[linkme::distributed_slice(TESTS)]
static HELLO_LOOP_NEXT_TO_C_HELLO: TestCase = TestCase {
    id: "app_loader_ymodem_hello_loop",
    requires: &[Requirement::Uart, Requirement::SecondUart],
    apps: &[
        App::LibtockCExample("c_hello"),
        App::LibtockCExample("tests/dynamic-app-loading/loader-ymodem"),
    ],
    build_only_apps: &[App::LibtockCExample("tests/hello_loop")],
    known_broken: &[],
    steps: &[&Within(Duration::from_secs(40), |ctx| {
        let uart = ctx.backend::<Qemu>()?.second_uart()?.try_clone()?;
        // The installed apps print in either order:
        let out = ctx.expect("[AppLoader] ymodem app started")?;
        if !out.contains("Hello World!") {
            ctx.expect("Hello World!")?;
        }
        let transfer = YmodemTransfer::start(ctx, &uart, App::LibtockCExample("tests/hello_loop"))?;
        for _ in 0..5 {
            ctx.expect("Hello")?;
        }
        transfer.finish()
    })],
};

/// Load two apps, one after the other.
#[linkme::distributed_slice(TESTS)]
static TWO_APPS: TestCase = TestCase {
    id: "app_loader_ymodem_two_apps",
    requires: &[Requirement::Uart, Requirement::SecondUart],
    apps: &[App::LibtockCExample(
        "tests/dynamic-app-loading/loader-ymodem",
    )],
    build_only_apps: &[
        App::LibtockCExample("c_hello"),
        App::LibtockCExample("tests/printf_long"),
    ],
    known_broken: &[],
    steps: &[&Within(Duration::from_secs(40), |ctx| {
        let uart = ctx.backend::<Qemu>()?.second_uart()?.try_clone()?;
        ctx.expect("[AppLoader] ymodem app started")?;
        let transfer = YmodemTransfer::start(ctx, &uart, App::LibtockCExample("c_hello"))?;
        ctx.expect("Hello World!")?;
        transfer.finish()?;
        let transfer =
            YmodemTransfer::start(ctx, &uart, App::LibtockCExample("tests/printf_long"))?;
        ctx.expect("This test makes sure that a greater than 64 byte message can be printed.")?;
        ctx.expect("And a short message.")?;
        transfer.finish()
    })],
};
