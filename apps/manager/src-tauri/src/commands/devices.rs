// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands on devices: create, rename, delete, start, stop, buttons, text, the device window. Every device
//! lives in the `luzd` service; the manager asks it.

use std::time::Duration;

use luz_api::types::devices::{DeviceInfo, DeviceState};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl};

use crate::commands::library::images;
use crate::error::{AppError, AppResult};
use crate::runtime::control::ControlCommand;
use crate::screen::mapping;
use crate::service::events::EVENT_NOTICE;
use crate::service::views::{DeviceDraft, DeviceView, StateReport, create_params, device_view};
use crate::service::{app_error, connect};
use crate::state::AppState;

/// A device of a prepared image starts with a copy of its disk: gigabytes, minutes on a slow or busy disk.
const CREATE_TIMEOUT: Duration = Duration::from_secs(20 * 60);

/// On a connection of its own: on the shared one the copy would hold up every other call of the window.
#[tauri::command]
pub async fn create_device(app: AppHandle, draft: DeviceDraft) -> AppResult<DeviceView> {
    let work = move || {
        let created = connect(&[])
            .and_then(|client| client.call_with_timeout("devices.create", Some(create_params(&draft)), CREATE_TIMEOUT))
            .map_err(app_error)?;
        let info: DeviceInfo =
            serde_json::from_value(created).map_err(|error| AppError::runtime(format!("devices.create: {error}")))?;
        Ok(device_view(info, &images(&app.state::<AppState>())?))
    };
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::runtime(error.to_string()))?
}

#[tauri::command(async)]
pub fn rename_device(state: State<'_, AppState>, id: String, name: String) -> AppResult<DeviceView> {
    let params = json!({ "device": id, "name": name.trim() });
    let info: DeviceInfo = state.service.call_as("devices.update", Some(params))?;
    Ok(device_view(info, &images(&state)?))
}

#[tauri::command(async)]
pub fn delete_device(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    if state.device(&id)?.state != DeviceState::Stopped {
        return Err(AppError::state("Stop the device before deleting it"));
    }
    if let Some(window) = app.get_webview_window(&crate::windows::device_label(&id)) {
        let _ = window.close();
    }
    state.service.call("devices.delete", Some(json!({ "device": id })))?;
    Ok(())
}

#[tauri::command(async)]
pub fn start_device(state: State<'_, AppState>, id: String, cold: Option<bool>) -> AppResult<StateReport> {
    let mut params = json!({ "device": id });
    // Only when chosen: a service before 1.9 does not know the member.
    if cold == Some(true) {
        params["cold"] = json!(true);
    }
    let info: DeviceInfo = state.service.call_as("devices.start", Some(params))?;
    Ok(device_view(info, &[]).status)
}

/// Asks Android to shut down; returns at once (the service kills the device after its timeout). The states
/// arrive as events. A device another program started is stopped too: the user asked for it here.
#[tauri::command]
pub fn stop_device(app: AppHandle, id: String) -> AppResult<()> {
    std::thread::spawn(move || {
        let params = json!({ "device": id, "force": true });
        if let Err(error) = app.state::<AppState>().service.call("devices.stop", Some(params)) {
            let _ = app.emit(EVENT_NOTICE, json!({ "id": id, "message": error.message }));
        }
    });
    Ok(())
}

/// A device button of the toolbar (`back`, `home`, `recents`, `power`, `volume_up`, …).
#[tauri::command]
pub fn press_button(state: State<'_, AppState>, id: String, button: String) -> AppResult<()> {
    let key = mapping::button_key(&button).ok_or_else(|| AppError::invalid("No such button"))?;
    state.command(&id, ControlCommand::Key(key.into()))
}

#[tauri::command]
pub fn type_text(state: State<'_, AppState>, id: String, text: String) -> AppResult<()> {
    if text.is_empty() {
        return Ok(());
    }
    state.command(&id, ControlCommand::Text(text))
}

/// Opens (or brings forward) the device's own window, sized for its screen. Asynchronous on purpose:
/// a web view created from a synchronous command (the UI thread) never loads on Windows.
#[tauri::command]
pub async fn open_device_window(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    let label = crate::windows::device_label(&id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let view = device_view(state.device(&id)?, &[]);
    let work_height = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| monitor.work_area().size.height as f64 / monitor.scale_factor())
        .unwrap_or(900.0);
    let (width, height) = window_size(view.profile.width, view.profile.height, work_height);
    // The page tells the device window from the manager by the window label (`device-<id>`).
    let url = WebviewUrl::App("index.html".into());
    let not_opened = |error: tauri::Error| AppError::runtime(format!("Could not open the device window: {error}"));
    crate::windows::device_window(&app, &label, url)
        .map_err(not_opened)?
        .title(format!("{} — Luzarix Emulator", view.name))
        .inner_size(width, height)
        .min_inner_size(280.0, 420.0)
        .maximizable(false)
        .decorations(false)
        .background_color(tauri::window::Color(11, 18, 40, 255))
        .center()
        .build()
        .map_err(not_opened)?;
    Ok(())
}

/// Logical size of a device window: the screen at most ~80 % of the work area high, the title bar above
/// and the side bar on the right (`src/features/device/device-window.tsx`; the window reports its exact
/// layout and is then sized to it, `device_frame`).
pub fn window_size(device_width: u32, device_height: u32, work_height: f64) -> (f64, f64) {
    const TITLE: f64 = 36.0;
    const SIDE_BAR: f64 = 52.0;
    let screen_height = (work_height * 0.8 - TITLE).clamp(400.0, 1200.0);
    let screen_width = screen_height * device_width as f64 / device_height.max(1) as f64;
    (screen_width + SIDE_BAR, screen_height + TITLE)
}

/// How long a device gets to say how it is.
const STATUS_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether a running device is idle: the runtime has lowered its share of the processor (`vm.status`
/// `power.processor`, LVMP 1.11). `None`: not known. Asking is not using the device (ADR 0030), so the question does
/// not wake it. A connection of its own: a device that does not answer holds up nothing else.
#[tauri::command]
pub async fn device_idle(id: String) -> Option<bool> {
    let ask = move || {
        let params = json!({ "device": id, "method": "vm.status" });
        let client = connect(&[]).ok()?;
        idle_of(&client.call_with_timeout("device.call", Some(params), STATUS_TIMEOUT).ok()?)
    };
    tauri::async_runtime::spawn_blocking(ask).await.ok().flatten()
}

/// What is decoded for a running device's apps (`vm.status` `video`, ADR 0041); `None`: not known, or Android
/// decodes everything by itself.
#[tauri::command]
pub async fn device_video(id: String) -> Option<serde_json::Value> {
    let ask = move || {
        let params = json!({ "device": id, "method": "vm.status" });
        let client = connect(&[]).ok()?;
        let status = client.call_with_timeout("device.call", Some(params), STATUS_TIMEOUT).ok()?;
        status.get("video").filter(|video| !video.is_null()).cloned()
    };
    tauri::async_runtime::spawn_blocking(ask).await.ok().flatten()
}

fn idle_of(status: &serde_json::Value) -> Option<bool> {
    match status["power"]["processor"].as_str()? {
        "reduced" | "economy" => Some(true),
        "usual" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_window_fits_the_screen() {
        let (width, height) = window_size(720, 1280, 1000.0);
        assert!((height - 800.0).abs() < 0.01);
        assert!((width - (764.0 * 720.0 / 1280.0 + 52.0)).abs() < 0.01);
    }

    #[test]
    fn idle_is_a_lowered_share_of_the_processor() {
        let of = |processor: &str| idle_of(&json!({ "power": { "processor": processor } }));
        assert_eq!((of("reduced"), of("economy"), of("usual")), (Some(true), Some(true), Some(false)));
        assert_eq!(idle_of(&json!({ "power": { "mode": "eco" } })), None);
        assert_eq!(idle_of(&json!({})), None);
    }
}
