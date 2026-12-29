// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Installs Microsoft's Visual C++ Redistributable (x64) when the user asks for it (ADR 0026, rule 9 of the
//! principles: a change of the system needs the user's consent). The interface shows what will run first.

use serde::Serialize;

use super::microsoft::{Installer, NOT_STARTED};
use crate::error::{AppError, AppResult};

const INSTALLER: Installer = Installer {
    url: "https://aka.ms/vc14/vc_redist.x64.exe",
    file_name: "vc_redist.x64.exe",
    // A progress bar of Microsoft's installer, no questions, no restart by itself.
    arguments: &["/install", "/passive", "/norestart"],
    elevated: true,
};

/// What the user sees after the installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallResult {
    Installed,
    /// Installed, Windows has to restart before the programs find it.
    RestartNeeded,
    /// The user did not allow the administrator permission.
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallReport {
    pub result: InstallResult,
    /// The runtime is there now.
    pub ready: bool,
    pub message: String,
}

/// What "Install" runs, as the user reads it before agreeing.
pub fn command_line() -> String {
    INSTALLER.command_line()
}

/// Downloads, checks and runs the Redistributable; blocks until Microsoft's installer ends.
pub fn install_vc_runtime() -> AppResult<InstallReport> {
    let result = outcome_of(INSTALLER.run()?)?;
    let runtime = super::report().vc_runtime;
    let message = match result {
        InstallResult::Cancelled => {
            "The installation was not allowed, nothing was installed.".to_string()
        }
        InstallResult::RestartNeeded => {
            "Installed. Restart Windows, then start the manager again.".to_string()
        }
        InstallResult::Installed if runtime.ready => {
            "The Visual C++ runtime is installed.".to_string()
        }
        InstallResult::Installed => {
            format!("Microsoft's installer finished, but {}.", runtime.message)
        }
    };
    Ok(InstallReport {
        result,
        ready: runtime.ready,
        message,
    })
}

/// What an exit code of the script (or of Microsoft's installer) means.
fn outcome_of(code: i32) -> AppResult<InstallResult> {
    match code {
        // Done; 1638: a newer one is installed already; 1641: Windows restarts by itself.
        0 | 1638 | 1641 => Ok(InstallResult::Installed),
        3010 => Ok(InstallResult::RestartNeeded),
        NOT_STARTED => Ok(InstallResult::Cancelled),
        other => Err(AppError::runtime(format!(
            "Microsoft's installer ended with code {other}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_what_the_user_is_told() {
        assert_eq!(
            command_line(),
            "vc_redist.x64.exe /install /passive /norestart"
        );
    }

    #[test]
    fn exit_codes_have_a_meaning() {
        assert_eq!(outcome_of(0).unwrap(), InstallResult::Installed);
        assert_eq!(outcome_of(1638).unwrap(), InstallResult::Installed);
        assert_eq!(outcome_of(3010).unwrap(), InstallResult::RestartNeeded);
        assert_eq!(outcome_of(NOT_STARTED).unwrap(), InstallResult::Cancelled);
        assert!(outcome_of(1603).unwrap_err().message.contains("1603"));
    }
}
