// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the system must have before the emulator runs (ADR 0026): Microsoft's Visual C++ runtime (x64). The programs
//! of the emulator import it, and it is not part of any release of ours. The same check as the service's `vc_runtime`
//! row of `host.check` (`luz_platform::vc_runtime`), made here as well because without the runtime `luzd` does not
//! start at all and cannot report anything.

mod command;
mod install;
mod microsoft;
mod webview2;

use serde::Serialize;

pub use command::run_command;
pub use install::{InstallReport, InstallResult, install_vc_runtime};

/// The Visual C++ runtime as the interface shows it.
#[derive(Debug, Clone, Serialize)]
pub struct VcRuntime {
    /// The programs can run.
    pub ready: bool,
    /// One line, in English.
    pub message: String,
    /// Microsoft's own Redistributable that "Install" downloads.
    pub download_url: &'static str,
    /// What "Install" runs, for the confirmation the user reads first.
    pub command: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub vc_runtime: VcRuntime,
}

pub fn report() -> Report {
    Report {
        vc_runtime: vc_runtime(),
    }
}

/// Why the service must not be started now (it would not run), if so. Only a runtime that is not there at all is
/// a reason: an old one lets the service start, and its `host.check` says what is wrong.
pub fn blocks_service() -> Option<String> {
    let runtime = vc_runtime();
    (!runtime.ready && is_missing()).then_some(runtime.message)
}

#[cfg(windows)]
fn vc_runtime() -> VcRuntime {
    use luz_platform::vc_runtime::{DOWNLOAD_URL, status};
    let (ready, message) = match status() {
        Ok(status) => (status.is_ready(), status.message()),
        // The registry could not be read: do not stand in the way, the service will say what it finds.
        Err(error) => (
            true,
            format!("the Visual C++ runtime could not be checked: {error}"),
        ),
    };
    VcRuntime {
        ready,
        message,
        download_url: DOWNLOAD_URL,
        command: install::command_line(),
    }
}

#[cfg(windows)]
fn is_missing() -> bool {
    matches!(
        luz_platform::vc_runtime::status(),
        Ok(luz_platform::vc_runtime::Status::Missing)
    )
}

#[cfg(not(windows))]
fn vc_runtime() -> VcRuntime {
    VcRuntime {
        ready: true,
        message: "not needed on this system".into(),
        download_url: "",
        command: String::new(),
    }
}

#[cfg(not(windows))]
fn is_missing() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_names_the_download_and_what_will_run() {
        let runtime = report().vc_runtime;
        assert!(!runtime.message.is_empty());
        #[cfg(windows)]
        {
            assert_eq!(
                runtime.download_url,
                "https://aka.ms/vc14/vc_redist.x64.exe"
            );
            assert_eq!(
                runtime.command,
                "vc_redist.x64.exe /install /passive /norestart"
            );
        }
    }

    #[test]
    fn a_ready_computer_does_not_block_the_service() {
        if report().vc_runtime.ready {
            assert_eq!(blocks_service(), None);
        }
    }
}
