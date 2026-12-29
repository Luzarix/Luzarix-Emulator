// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of the system prerequisites (ADR 0026): is Microsoft's Visual C++ runtime there, and installing it when the
//! user agrees. Neither needs the service: without the runtime it cannot start.

use crate::error::{AppError, AppResult};
use crate::prerequisites::{self, InstallReport, Report};

/// What the system has of what the emulator needs.
#[tauri::command]
pub fn prerequisites() -> Report {
    prerequisites::report()
}

/// Downloads Microsoft's Visual C++ Redistributable, checks its signature and runs it (Windows asks for the
/// administrator permission); the interface has shown what runs and has the user's consent.
#[tauri::command]
pub async fn install_vc_runtime() -> AppResult<InstallReport> {
    let joined = tauri::async_runtime::spawn_blocking(prerequisites::install_vc_runtime).await;
    joined.map_err(|error| AppError::runtime(error.to_string()))?
}
