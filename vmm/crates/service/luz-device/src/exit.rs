// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `exit.json` in the device folder: how the run ended (ADR 0021, 0046); the service reads it after the runtime ends.
//! Every end the runtime lives to see leaves one, so a device without it lost its runtime.

use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const EXIT_FILE: &str = "exit.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitReport {
    /// `gpu_lost`, `vm_failed` (crosvm ended with an error or crashed), `vm_ended` for another end nobody asked for
    /// that needs a word, or `stopped`: a client or Android ended the device.
    pub reason: String,
    /// The line of crosvm's log that says so; with `vm_failed` and `vm_ended` the reason for people.
    pub detail: String,
    /// Whether Android had booted.
    pub booted: bool,
    /// Wall clock, ms since the Unix epoch.
    pub at_ms: u64,
}

impl ExitReport {
    pub fn gpu_lost(detail: &str, booted: bool) -> ExitReport {
        ExitReport::of("gpu_lost", detail, booted)
    }

    pub fn vm_failed(detail: &str, booted: bool) -> ExitReport {
        ExitReport::of("vm_failed", detail, booted)
    }

    pub fn vm_ended(detail: &str, booted: bool) -> ExitReport {
        ExitReport::of("vm_ended", detail, booted)
    }

    pub fn stopped(booted: bool) -> ExitReport {
        ExitReport::of("stopped", "", booted)
    }

    fn of(reason: &str, detail: &str, booted: bool) -> ExitReport {
        let at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            });
        ExitReport {
            reason: reason.into(),
            detail: detail.into(),
            booted,
            at_ms,
        }
    }

    pub fn write(&self, device_dir: &Path) -> io::Result<()> {
        let text = serde_json::to_string(self).map_err(io::Error::other)?;
        fs::write(device_dir.join(EXIT_FILE), text)
    }
}

/// Removes the report of the previous run.
pub fn clear(device_dir: &Path) {
    let _ = fs::remove_file(device_dir.join(EXIT_FILE));
}
