// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands on key maps: read and keep an app's map, and take one to or from a file the user picks.

use std::fs;

use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::AppResult;
use crate::library::keymaps;
use crate::state::AppState;

#[tauri::command]
pub async fn keymap_load(state: State<'_, AppState>, package: String) -> AppResult<Option<String>> {
    keymaps::load(&state.config_dir, &package)
}

#[tauri::command]
pub async fn keymap_save(state: State<'_, AppState>, package: String, text: String) -> AppResult<()> {
    keymaps::save(&state.config_dir, &package, &text)
}

/// Writes the map to the file the user picks; `false` when the dialog is closed.
#[tauri::command]
pub async fn keymap_export(app: AppHandle, name: String, text: String) -> AppResult<bool> {
    let dialog = app.dialog().file().set_title("Export the key map").add_filter("Key map", &["json"]);
    let picked = dialog.set_file_name(name).blocking_save_file();
    let Some(path) = picked.and_then(|path| path.into_path().ok()) else {
        return Ok(false);
    };
    fs::write(path, text)?;
    Ok(true)
}

/// The text of the file the user picks; `None` when the dialog is closed.
#[tauri::command]
pub async fn keymap_import(app: AppHandle) -> AppResult<Option<String>> {
    let dialog = app.dialog().file().set_title("Import a key map").add_filter("Key map", &["json"]);
    match dialog.blocking_pick_file().and_then(|path| path.into_path().ok()) {
        Some(path) => keymaps::read_limited(&path).map(Some),
        None => Ok(None),
    }
}
