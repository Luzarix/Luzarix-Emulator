// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The same check and installation as command line arguments, for the installer (`nsis/hooks.nsh`): no window, the
//! answer is the exit code. The installer asks the user before it passes `--install-vc-runtime`; `--install-webview2`
//! comes before anything is installed, as the Manager has no window without it.

use super::InstallResult;

const CHECK: &str = "--check-vc-runtime";
const INSTALL: &str = "--install-vc-runtime";
const INSTALL_WEBVIEW2: &str = "--install-webview2";

/// The exit code of a runtime that is there.
const READY: i32 = 0;
/// The runtime is missing or too old, or was not installed.
const NOT_READY: i32 = 1;
/// Installed, Windows has to restart (the number of Microsoft's installers).
const RESTART_NEEDED: i32 = 3010;

/// Runs the command `argument` names and gives the exit code; `None` for any other argument.
pub fn run_command(argument: &str) -> Option<i32> {
    match argument {
        CHECK => Some(code_of_state(super::report().vc_runtime.ready)),
        INSTALL => Some(match super::install_vc_runtime() {
            Ok(report) if report.result == InstallResult::RestartNeeded => RESTART_NEEDED,
            Ok(report) => code_of_state(report.ready),
            Err(_) => NOT_READY,
        }),
        INSTALL_WEBVIEW2 => Some(code_of_state(super::webview2::install_webview2())),
        _ => None,
    }
}

fn code_of_state(ready: bool) -> i32 {
    if ready { READY } else { NOT_READY }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_arguments_open_the_manager() {
        assert_eq!(run_command("--something"), None);
    }

    #[test]
    fn the_check_answers_with_its_exit_code() {
        let expected = code_of_state(super::super::report().vc_runtime.ready);
        assert_eq!(run_command(CHECK), Some(expected));
    }
}
