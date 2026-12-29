// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A device's whole configuration (`luz-config`): read it, save it through `devices.update`, keep it in a file.
//! The service judges it; its refusal reaches the interface with the member it names (`AppError.detail`).

use std::fs;
use std::io::Read;
use std::path::PathBuf;

use luz_api::types::devices::DeviceState;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};
use crate::service::{self, app_error};
use crate::state::AppState;

/// A configuration is a few kilobytes; a larger file is something else.
const FILE_LIMIT: u64 = 1024 * 1024;
const EXTENSION: &str = ".luz.json";

#[derive(Serialize)]
pub struct DeviceConfigView {
    state: DeviceState,
    creator: String,
    config: Value,
}

#[tauri::command(async)]
pub fn get_device_config(state: State<'_, AppState>, id: String) -> AppResult<DeviceConfigView> {
    let info = state.device(&id)?;
    Ok(DeviceConfigView {
        state: info.state,
        creator: info.creator.clone(),
        config: serde_json::to_value(&info.config)?,
    })
}

/// Replaces the configuration whole. The service refuses it while the device is not stopped, unless its proxy alone
/// differs (ADR 0049): then the device is asked too, so the call has a thread and a connection of its own.
#[tauri::command(async)]
pub fn update_device_config(id: String, config: Value) -> AppResult<()> {
    let client = service::connect(&[]).map_err(app_error)?;
    let params = json!({ "device": id, "config": config });
    client
        .call("devices.update", Some(params))
        .map_err(app_error)?;
    Ok(())
}

/// The profiles with their values (`profiles.list`, lea/1 1.9), passed on as the service gives them, so that the
/// manager keeps no numbers of its own; empty for a service without the method.
#[tauri::command(async)]
pub fn profiles(state: State<'_, AppState>) -> AppResult<Value> {
    if !state.service.offers("profiles.list") {
        return Ok(json!([]));
    }
    let mut result = state.service.call("profiles.list", None)?;
    Ok(result["profiles"].take())
}

/// Asks where to keep the file and writes it; `false` when the dialog is closed.
#[tauri::command]
pub async fn save_config_file(app: AppHandle, name: String, text: String) -> AppResult<bool> {
    let picked = app
        .dialog()
        .file()
        .set_title("Save the device configuration")
        .add_filter("Device configuration", &["json"])
        .set_file_name(name)
        .blocking_save_file();
    let Some(path) = picked.and_then(|path| path.into_path().ok()) else {
        return Ok(false);
    };
    fs::write(with_extension(path), text)?;
    Ok(true)
}

/// The text of the file the user picks; `None` when the dialog is closed.
#[tauri::command]
pub async fn load_config_file(app: AppHandle) -> AppResult<Option<String>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Load a device configuration")
        .add_filter("Device configuration", &["json"])
        .blocking_pick_file();
    match picked.and_then(|path| path.into_path().ok()) {
        Some(path) => read_limited(&path).map(Some),
        None => Ok(None),
    }
}

/// A name typed without `.luz.json` still gets it.
fn with_extension(path: PathBuf) -> PathBuf {
    let Some(name) = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
    else {
        return path;
    };
    if name.to_ascii_lowercase().ends_with(EXTENSION) {
        return path;
    }
    let stem = name
        .strip_suffix(".json")
        .or_else(|| name.strip_suffix(".luz"))
        .unwrap_or(&name);
    path.with_file_name(format!("{stem}{EXTENSION}"))
}

fn read_limited(path: &std::path::Path) -> AppResult<String> {
    let mut text = String::new();
    fs::File::open(path)?
        .take(FILE_LIMIT + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > FILE_LIMIT {
        return Err(AppError::invalid(
            "This file is too large for a device configuration",
        ));
    }
    // Editors on Windows may add a byte order mark, which JSON does not take.
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

#[cfg(test)]
mod tests;
