// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A device's sound (`audio.*` of LVMP 1.12, ADR 0036): its volume on this computer and what its apps record. The
//! microphone is opened only when the user chooses it; the manager keeps none of these choices.

use serde_json::{Map, Value, json};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

fn call(state: &AppState, id: &str, method: &str, params: Value) -> AppResult<Value> {
    state.service.call("device.call", Some(json!({ "device": id, "method": method, "params": params })))
}

/// Volume and mute; only what is given changes. Returns the new state.
#[tauri::command]
pub async fn sound_output(
    state: State<'_, AppState>,
    id: String,
    volume: Option<u8>,
    muted: Option<bool>,
) -> AppResult<Value> {
    call(&state, &id, "audio.output.set", output_params(volume, muted))
}

fn output_params(volume: Option<u8>, muted: Option<bool>) -> Value {
    let mut params = Map::new();
    if let Some(volume) = volume {
        params.insert("volume".into(), volume.min(100).into());
    }
    if let Some(muted) = muted {
        params.insert("muted".into(), muted.into());
    }
    params.into()
}

/// What the device's apps record: `silence`, `microphone` or `file` (with `path`). Returns the new state.
#[tauri::command]
pub async fn sound_input(
    state: State<'_, AppState>,
    id: String,
    source: String,
    path: Option<String>,
    repeat: bool,
) -> AppResult<Value> {
    call(&state, &id, "audio.input.set", input_params(&source, path, repeat)?)
}

fn input_params(source: &str, path: Option<String>, repeat: bool) -> AppResult<Value> {
    match (source, path) {
        ("silence" | "microphone", _) => Ok(json!({ "source": source })),
        ("file", Some(path)) => Ok(json!({ "source": source, "path": path, "repeat": repeat })),
        _ => Err(AppError::invalid("Choose a WAV file")),
    }
}

/// The WAV file the user picks; `None` when the dialog is closed.
#[tauri::command]
pub async fn pick_wav(app: AppHandle) -> AppResult<Option<String>> {
    let picked = app.dialog().file().set_title("Apps record this file").add_filter("WAV audio", &["wav"]);
    let path = picked.blocking_pick_file().and_then(|path| path.into_path().ok());
    Ok(path.map(|path| path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_given_is_sent() {
        assert_eq!(output_params(Some(200), None), json!({ "volume": 100 }));
        assert_eq!(output_params(None, Some(true)), json!({ "muted": true }));
        assert_eq!(input_params("microphone", Some("x".into()), true).unwrap(), json!({ "source": "microphone" }));
        let file = input_params("file", Some("C:\\a.wav".into()), true).unwrap();
        assert_eq!(file, json!({ "source": "file", "path": "C:\\a.wav", "repeat": true }));
        assert!(input_params("file", None, false).is_err());
    }
}
