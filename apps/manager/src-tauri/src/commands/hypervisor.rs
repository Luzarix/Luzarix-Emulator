// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of the hypervisor card: each runs only after the user's click, the restart after a confirmation. Neither
//! needs the service.

use crate::error::{AppError, AppResult};
use crate::hypervisor::{self, TurnOn};

/// Switches "Windows Hypervisor Platform" on; Windows asks for the administrator permission.
#[tauri::command]
pub async fn turn_on_hypervisor() -> AppResult<TurnOn> {
    let joined = tauri::async_runtime::spawn_blocking(hypervisor::turn_on).await;
    joined.map_err(|error| AppError::runtime(error.to_string()))?
}

#[tauri::command]
pub async fn restart_windows() -> AppResult<()> {
    let joined = tauri::async_runtime::spawn_blocking(hypervisor::restart).await;
    joined.map_err(|error| AppError::runtime(error.to_string()))?
}
