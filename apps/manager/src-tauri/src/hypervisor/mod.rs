// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Switching on Windows' feature "Windows Hypervisor Platform", which devices run on, when the user asks for it, and
//! restarting Windows afterwards (rule 9 of the principles: a change of the system needs the user's consent). Both
//! run a program of Windows' system folder directly, with no shell in between. What would run is built here; running
//! it is a function handed in, which the tests replace.

#[cfg(windows)]
mod windows;

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, AppResult};

/// Microsoft's installers and DISM: done, Windows has to restart.
const RESTART_NEEDED: u32 = 3010;

/// A program and its arguments as Windows gets them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub arguments: &'static str,
}

/// How an elevated program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Code(u32),
    /// The user did not allow the administrator permission.
    Refused,
}

/// What "Turn on" did, as the interface hears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum TurnOn {
    /// The feature is on; it works after a restart.
    RestartNeeded,
    Refused,
    Failed {
        code: u32,
    },
}

fn turn_on_launch(system: &Path) -> Launch {
    Launch {
        program: system.join("dism.exe"),
        arguments: "/online /enable-feature /featurename:HypervisorPlatform /all /norestart",
    }
}

fn restart_launch(system: &Path) -> Launch {
    Launch {
        program: system.join("shutdown.exe"),
        arguments: "/r /t 0",
    }
}

/// Runs DISM through `elevated`, which asks for the administrator permission and waits.
fn turn_on_with(
    system: &Path,
    elevated: impl FnOnce(&Launch) -> io::Result<Ended>,
) -> AppResult<TurnOn> {
    let ended = elevated(&turn_on_launch(system)).map_err(|error| {
        AppError::runtime(format!("Windows' DISM could not be started: {error}"))
    })?;
    Ok(match ended {
        Ended::Code(0 | RESTART_NEEDED) => TurnOn::RestartNeeded,
        Ended::Code(code) => TurnOn::Failed { code },
        Ended::Refused => TurnOn::Refused,
    })
}

/// Restarts Windows through `plain`, which needs no permission; the interface has asked the user first.
fn restart_with(system: &Path, plain: impl FnOnce(&Launch) -> io::Result<Ended>) -> AppResult<()> {
    let failed =
        |reason: String| AppError::runtime(format!("Windows could not be restarted: {reason}"));
    match plain(&restart_launch(system)) {
        Ok(Ended::Code(0)) => Ok(()),
        Ok(Ended::Code(code)) => Err(failed(format!("shutdown ended with code {code}"))),
        Ok(Ended::Refused) => Err(failed("it was not allowed".into())),
        Err(error) => Err(failed(error.to_string())),
    }
}

/// Blocks while the permission prompt and DISM run.
#[cfg(windows)]
pub fn turn_on() -> AppResult<TurnOn> {
    turn_on_with(&windows::system_folder()?, windows::run_elevated)
}

#[cfg(windows)]
pub fn restart() -> AppResult<()> {
    restart_with(&windows::system_folder()?, windows::run_plain)
}

#[cfg(not(windows))]
pub fn turn_on() -> AppResult<TurnOn> {
    Err(AppError::runtime(
        "Windows Hypervisor Platform is a part of Windows",
    ))
}

#[cfg(not(windows))]
pub fn restart() -> AppResult<()> {
    Err(AppError::runtime("Restarting is offered on Windows only"))
}

#[cfg(test)]
mod tests;
