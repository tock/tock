// Licensed under the Apache License, Version 2.0 or the MIT License.
// SPDX-License-Identifier: Apache-2.0 OR MIT
// Copyright Tock Contributors 2026.

//! Helpers for tests which load apps while the kernel runs.

use crate::test_cases::{App, Ctx};
use anyhow::{Context, Result, bail, ensure};
use fs_err as fs;
use log::info;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Longest time a transfer of an app may take.
const TRANSFER_TIME: Duration = Duration::from_secs(10);

/// Interval in which [`YmodemTransfer::finish`] checks whether a transfer
/// completed.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Transfer of an app's TBF to the board with YMODEM.
///
/// This runs on its own thread, such that the test can read the console in the
/// meantime: libtock-c's `loader-ymodem` app only completes a transfer once its
/// console output has been read.
pub struct YmodemTransfer {
    app: App,
    start: Instant,
    thread: JoinHandle<io::Result<u64>>,
}

impl YmodemTransfer {
    /// Start sending `app`, which must be one of the test's apps, over `uart`.
    pub fn start(ctx: &mut Ctx, uart: &UnixStream, app: App) -> Result<YmodemTransfer> {
        let board = ctx.board();
        let target = board
            .libtock_c_targets
            .first()
            .with_context(|| format!("{board} has no libtock-c targets"))?;
        let dir = tempfile::tempdir()?;
        let tbf = extract_tbf(ctx.tab(app)?, target, dir.path())?;

        ctx.charge(TRANSFER_TIME)?;
        info!("  sending {app:?} over YMODEM");
        let (input, mut output) = (uart.try_clone()?, uart.try_clone()?);
        let thread = std::thread::spawn(move || {
            // Keep the directory until the transfer is done:
            let _dir = dir;
            let mut reader = rzsz::serial::reader::ModemReader::new(input, 16384);
            rzsz::ymodem::ymodem_send(&mut reader, &mut output, &[&tbf], true, 0)
        });
        Ok(YmodemTransfer {
            app,
            start: Instant::now(),
            thread,
        })
    }

    /// Wait for the transfer to complete, for at most [`TRANSFER_TIME`] since
    /// it started.
    ///
    /// A transfer which does not complete in time is left running: it fails
    /// once the board is reset, which closes its UART.
    pub fn finish(self) -> Result<()> {
        let app = self.app;
        while !self.thread.is_finished() {
            ensure!(
                self.start.elapsed() <= TRANSFER_TIME,
                "YMODEM transfer of {app:?} took longer than {TRANSFER_TIME:?}"
            );
            std::thread::sleep(POLL_INTERVAL);
        }
        match self.thread.join() {
            Ok(result) => result
                .map(drop)
                .with_context(|| format!("YMODEM transfer of {app:?} failed")),
            Err(_) => bail!("YMODEM transfer of {app:?} panicked"),
        }
    }
}

/// Extract the TBF for the libtock-c target `target` (an entry of
/// [`Board::libtock_c_targets`](crate::boards::Board::libtock_c_targets)) from
/// `tab` into `dir`. Returns the path of the TBF.
fn extract_tbf(tab: &Path, target: &str, dir: &Path) -> Result<PathBuf> {
    // A target is either an architecture, or `<arch>|<name>|<flash>|<ram>`:
    let name = format!("{}.tbf", target.split('|').nth(1).unwrap_or(target));
    let path = dir.join(&name);

    // TABs are tar archives with one TBF per target:
    for entry in tar::Archive::new(fs::File::open(tab)?).entries()? {
        let mut entry = entry?;
        if entry.path()?.ends_with(&name) {
            entry.unpack(&path)?;
            return Ok(path);
        }
    }
    bail!("{} does not contain {name}", tab.display())
}
