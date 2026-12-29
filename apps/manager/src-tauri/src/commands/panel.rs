// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a device window asks about the device besides its screen: its events, and turning its picture.

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, State};

use crate::error::{AppError, AppResult};
use crate::service::{app_error, device_events};
use crate::state::AppState;

/// The device runs: the window gets its display and sound state now and their changes as events.
#[tauri::command]
pub fn watch_device(state: State<'_, AppState>, id: String) {
    state.watched.watch(&id);
}

/// What "Rotate" did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rotated {
    Turned,
    /// The app in front fixes its orientation.
    Kept,
    /// The image or the runtime cannot turn the picture.
    Unsupported,
}

#[tauri::command]
pub async fn rotate_device(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<Rotated> {
    let call = |method: &str, params: Value| {
        let params = json!({ "device": id, "method": method, "params": params });
        state.service.request("device.call", Some(params))
    };
    let before = call("display.info", json!({})).map_err(app_error)?;
    let was = before["displays"][0]["rotation"].as_str().unwrap_or("portrait");
    let target = opposite(was);
    let after = match call("display.rotate", json!({ "rotation": target })) {
        Ok(after) => after,
        Err(error) if error.kind == "not_supported" => return Ok(Rotated::Unsupported),
        Err(error) => return Err::<Rotated, AppError>(app_error(error)),
    };
    if after["rotation"] == target {
        device_events::display(&app, &id, &after);
        return Ok(Rotated::Turned);
    }
    // The turn stays locked otherwise, and the next app that can turn would open sideways.
    let after = call("display.rotate", json!({ "rotation": was })).map_err(app_error)?;
    device_events::display(&app, &id, &after);
    Ok(Rotated::Kept)
}

fn opposite(rotation: &str) -> &'static str {
    if rotation.starts_with("landscape") { "portrait" } else { "landscape" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_goes_between_portrait_and_landscape() {
        assert_eq!(opposite("portrait"), "landscape");
        assert_eq!(opposite("portrait_reversed"), "landscape");
        assert_eq!(opposite("landscape"), "portrait");
        assert_eq!(opposite("landscape_reversed"), "portrait");
    }
}
