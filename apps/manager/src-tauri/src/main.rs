// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The installer's questions (`nsis/hooks.nsh`) are answered without a window.
    let argument = std::env::args().nth(1).unwrap_or_default();
    if let Some(code) = luzarix_emulator_manager::prerequisites::run_command(&argument) {
        std::process::exit(code);
    }
    luzarix_emulator_manager::run();
}
