// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of Google services and other layers (ADR 0012): the package the user brings once, and the registration
//! helper of a device that is not Play Protect certified. The service builds and keeps the layers (`layers.*`).

use std::time::Duration;

use luz_api::types::layers::{LayerInfo, LayerList};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};
use crate::service::{self, app_error};
use crate::state::AppState;

/// Building a layer unpacks and writes hundreds of megabytes.
const ADD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Google's page where a user registers an uncertified device by its GSF id.
const REGISTRATION_PAGE: &str = "https://www.google.com/android/uncertified";

#[tauri::command(async)]
pub fn layers(state: State<'_, AppState>) -> AppResult<Vec<LayerInfo>> {
    Ok(state
        .service
        .call_as::<LayerList>("layers.list", None)?
        .layers)
}

/// The package file the user picks; `None` when the dialog is closed.
#[tauri::command]
pub async fn pick_package(app: AppHandle) -> AppResult<Option<String>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Google services package")
        .add_filter("Package archive", &["zip"])
        .blocking_pick_file();
    Ok(picked
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned()))
}

/// Builds a layer from the package; on its own connection, so other calls go on while it runs. Progress comes as
/// `layer-progress` events.
#[tauri::command]
pub async fn add_layer(path: String, name: Option<String>) -> AppResult<LayerInfo> {
    let client = service::connect(&[]).map_err(app_error)?;
    let result = client
        .call_with_timeout(
            "layers.add",
            Some(json!({ "path": path, "name": name })),
            ADD_TIMEOUT,
        )
        .map_err(app_error)?;
    serde_json::from_value(result)
        .map_err(|error| AppError::runtime(format!("layers.add: {error}")))
}

/// A new layer from `layer` and the Google apps that updated themselves on the running `device` (ADR 0016); on its
/// own connection, as `add_layer`. Progress comes as `layer-progress` events (stage `pull` first).
#[tauri::command]
pub async fn refresh_layer(layer: String, device: String) -> AppResult<LayerInfo> {
    let client = service::connect(&[]).map_err(app_error)?;
    let result = client
        .call_with_timeout(
            "layers.refresh",
            Some(json!({ "layer": layer, "device": device })),
            ADD_TIMEOUT,
        )
        .map_err(app_error)?;
    serde_json::from_value(result)
        .map_err(|error| AppError::runtime(format!("layers.refresh: {error}")))
}

#[tauri::command(async)]
pub fn delete_layer(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state
        .service
        .call("layers.delete", Some(json!({ "layer": id })))?;
    Ok(())
}

/// What the registration helper shows.
#[derive(Serialize)]
pub struct Registration {
    /// The device's GSF id; `None` until it has checked in with Google (a minute or two after the first start).
    gsf_id: Option<String>,
    page: &'static str,
}

#[tauri::command(async)]
pub fn google_registration(state: State<'_, AppState>, id: String) -> AppResult<Registration> {
    let params = json!({ "device": id, "method": "agent.google.id" });
    let result = state.service.call("device.call", Some(params))?;
    let gsf_id = result["gsf_id"].as_str().map(str::to_string);
    Ok(Registration {
        gsf_id,
        page: REGISTRATION_PAGE,
    })
}

/// Opens Google's registration page in the default browser.
#[tauri::command]
pub fn open_registration_page() -> AppResult<()> {
    std::process::Command::new("explorer")
        .arg(REGISTRATION_PAGE)
        .spawn()?;
    Ok(())
}
