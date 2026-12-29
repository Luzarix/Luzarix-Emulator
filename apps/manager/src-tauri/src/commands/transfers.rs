// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Installing apps and copying files into a device (LVMP 1.12 `app.install`, `file.put`). Each transfer has a control
//! connection of its own and runs off the UI thread; its progress goes to the window that asked.

use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};
use crate::lvmp::{Client, LvmpError};
use crate::state::AppState;

/// Device window event with `{id, name, percent}` of a running transfer.
const EVENT_PROGRESS: &str = "transfer-progress";
const CONNECT: Duration = Duration::from_secs(5);

/// Why a transfer did not happen: what the interface turns into words (`transfer-reasons.ts`).
#[derive(Debug, Serialize)]
pub struct Failure {
    message: String,
    /// `data.kind` of the device's error.
    reason: Option<String>,
    detail: Option<String>,
}

impl From<AppError> for Failure {
    fn from(error: AppError) -> Failure {
        Failure { message: error.message, reason: None, detail: None }
    }
}

impl From<LvmpError> for Failure {
    fn from(error: LvmpError) -> Failure {
        Failure { message: error.message, reason: Some(error.kind), detail: error.detail }
    }
}

/// The APKs the user picks for "Install app…"; empty when the dialog is closed.
#[tauri::command]
pub async fn pick_apps(app: AppHandle) -> AppResult<Vec<String>> {
    let picked = app.dialog().file().set_title("Install app").add_filter("Android app", &["apk"]).blocking_pick_files();
    let paths = picked.unwrap_or_default().into_iter().filter_map(|path| path.into_path().ok());
    Ok(paths.map(|path| path.to_string_lossy().into_owned()).collect())
}

fn connect(app: &AppHandle, id: &str, events: &[&str]) -> Result<Client, Failure> {
    let endpoint = app.state::<AppState>().service.call("device.endpoint", Some(json!({ "device": id })));
    let endpoint = endpoint?;
    let pipe = endpoint["lvmp"].as_str().unwrap_or_default();
    Ok(Client::connect(pipe, events, CONNECT)?)
}

/// Runs `method` on a connection of its own, passing its progress to `window`.
async fn transfer(window: WebviewWindow, id: String, method: &'static str, params: Value) -> Result<Value, Failure> {
    let work = move || {
        let mut client = connect(window.app_handle(), &id, &["transfer.progress"])?;
        if !client.supports(method) {
            let message = "Restart the device to use this".to_string();
            return Err(Failure { message, reason: Some("not_supported".into()), detail: None });
        }
        let result = client.call_following(method, params, &mut |event, payload| {
            if event == "transfer.progress" {
                let _ = window.emit_to(window.label(), EVENT_PROGRESS, payload);
            }
        });
        Ok(result?)
    };
    let done = tauri::async_runtime::spawn_blocking(work).await;
    done.map_err(|error| Failure::from(AppError::runtime(error.to_string())))?
}

#[tauri::command]
pub async fn install_app(
    window: WebviewWindow,
    id: String,
    files: Vec<String>,
    request: String,
) -> Result<Value, Failure> {
    transfer(window, id, "app.install", json!({ "files": files, "request": request })).await
}

#[tauri::command]
pub async fn put_file(window: WebviewWindow, id: String, file: String, request: String) -> Result<Value, Failure> {
    transfer(window, id, "file.put", json!({ "file": file, "request": request })).await
}

#[tauri::command]
pub async fn cancel_transfer(app: AppHandle, id: String, request: String) -> Result<(), Failure> {
    let work = move || {
        connect(&app, &id, &[])?.call("transfer.cancel", json!({ "id": request }))?;
        Ok(())
    };
    let done = tauri::async_runtime::spawn_blocking(work).await;
    done.map_err(|error| Failure::from(AppError::runtime(error.to_string())))?
}
