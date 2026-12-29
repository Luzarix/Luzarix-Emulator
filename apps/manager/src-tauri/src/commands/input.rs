// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Input a device window sends besides what its screen takes by itself: the computer's gamepad (ADR 0042).

use std::collections::BTreeMap;

use serde_json::json;
use tauri::{State, WebviewWindow};

use crate::error::AppResult;
use crate::runtime::control::ControlCommand;
use crate::state::AppState;

/// The whole state of the gamepad for the device (`input.gamepad`).
#[tauri::command]
pub async fn gamepad_state(
    state: State<'_, AppState>,
    id: String,
    buttons: Vec<String>,
    axes: BTreeMap<String, f32>,
) -> AppResult<()> {
    state.command(&id, ControlCommand::Gamepad(json!({ "buttons": buttons, "axes": axes })))
}

/// Whether the window is the one in front. The web view's own focus does not tell: the screen surface has the
/// keyboard while the window is used.
#[tauri::command]
pub fn window_in_front(window: WebviewWindow) -> bool {
    in_front(&window)
}

#[cfg(windows)]
fn in_front(window: &WebviewWindow) -> bool {
    window.hwnd().is_ok_and(|hwnd| crate::screen::in_front(hwnd.0 as isize))
}

#[cfg(not(windows))]
fn in_front(window: &WebviewWindow) -> bool {
    window.is_focused().unwrap_or(false)
}
