// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a key map needs of the running device (ADR 0042): the keys the screen surface takes, the captured mouse,
//! the fingers it puts down and which app is in front.

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::runtime::control::{ControlCommand, TouchAction, TouchEvent};
use crate::screen::ScreenView;
use crate::service::app_error;
use crate::state::AppState;

fn with_screen<T>(state: &AppState, id: &str, run: impl FnOnce(&ScreenView) -> T) -> AppResult<T> {
    let screens = state.screens.lock().map_err(|_| AppError::runtime("screens lock"))?;
    screens.get(id).map(run).ok_or_else(|| AppError::state("The screen is not on yet"))
}

/// The keys the screen takes from the device; none ends the map. Synchronous: the screen lives on the UI thread.
#[tauri::command]
pub fn keymap_keys(state: State<'_, AppState>, id: String, keys: Vec<String>) -> AppResult<()> {
    with_screen(&state, &id, |screen| screen.set_keys(keys))
}

#[tauri::command]
pub fn keymap_lock(state: State<'_, AppState>, id: String, locked: bool) -> AppResult<()> {
    with_screen(&state, &id, |screen| screen.set_lock(locked))
}

/// One finger of a key map, at a point of the upright picture given in fractions of it.
#[derive(Debug, Deserialize)]
pub struct FingerEvent {
    pointer: u8,
    action: TouchAction,
    x: f64,
    y: f64,
}

/// Synchronous, so the events keep their order.
#[tauri::command]
pub fn keymap_touch(state: State<'_, AppState>, id: String, events: Vec<FingerEvent>) -> AppResult<()> {
    let touches = with_screen(&state, &id, |screen| {
        let touch = |event: &FingerEvent| {
            let (x, y) = screen.at_fraction(event.x, event.y)?;
            Some(TouchEvent { pointer: event.pointer, action: event.action, x, y })
        };
        events.iter().filter_map(touch).collect::<Vec<_>>()
    })?;
    for touch in touches {
        state.command(&id, ControlCommand::Touch(touch))?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Front {
    /// Counts the screen's changes; give it back to skip reading an unchanged screen.
    generation: u64,
    /// `None`: unchanged since `since`.
    package: Option<String>,
}

/// The app of the window in front, read from the UI tree (`agent.ui.tree`): nothing else tells it.
#[tauri::command]
pub async fn app_in_front(state: State<'_, AppState>, id: String, since: Option<u64>) -> AppResult<Front> {
    let mut params = json!({});
    if let Some(since) = since {
        params["since"] = since.into();
    }
    let call = json!({ "device": id, "method": "agent.ui.tree", "params": params });
    let tree = state.service.request("device.call", Some(call)).map_err(app_error)?;
    Ok(Front {
        generation: tree["generation"].as_u64().unwrap_or(0),
        package: tree["xml"].as_str().and_then(package_of),
    })
}

/// The package of the tree's root node.
fn package_of(xml: &str) -> Option<String> {
    let start = xml.find(" package=\"")? + " package=\"".len();
    let name = &xml[start..start + xml[start..].find('"')?];
    (!name.is_empty()).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_s_package_is_the_app_in_front() {
        let xml = r#"<?xml version='1.0'?><hierarchy rotation="0"><node index="0" package="com.example.game" class="a"><node package="other"/></node></hierarchy>"#;
        assert_eq!(package_of(xml).as_deref(), Some("com.example.game"));
        assert_eq!(package_of(""), None, "unchanged");
    }
}
