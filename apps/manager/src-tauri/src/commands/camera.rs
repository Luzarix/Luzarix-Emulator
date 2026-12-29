// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a device's cameras show (`camera.*` of LVMP 1.12, ADR 0038): the webcams of this computer and the source the
//! user picks. The webcam is turned on by the device's runtime only while an app uses a camera; the manager keeps none
//! of these choices.

use serde_json::{Map, Value, json};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

fn call(state: &AppState, id: &str, method: &str, params: Value) -> AppResult<Value> {
    state.service.call(
        "device.call",
        Some(json!({ "device": id, "method": method, "params": params })),
    )
}

/// `{webcams: [{id, name}]}`. Listing them turns none on.
#[tauri::command]
pub async fn camera_webcams(state: State<'_, AppState>, id: String) -> AppResult<Value> {
    call(&state, &id, "camera.webcams", json!({}))
}

/// `source`: `test_picture`, `webcam` (with `webcam`), `image` or `video` (with `path`; a video may `repeat`).
/// Returns the new state.
#[tauri::command]
pub async fn camera_source(
    state: State<'_, AppState>,
    id: String,
    source: String,
    webcam: Option<String>,
    path: Option<String>,
    repeat: bool,
) -> AppResult<Value> {
    call(
        &state,
        &id,
        "camera.source.set",
        source_params(&source, webcam, path, repeat)?,
    )
}

fn source_params(
    source: &str,
    webcam: Option<String>,
    path: Option<String>,
    repeat: bool,
) -> AppResult<Value> {
    let mut params = Map::new();
    params.insert("source".into(), source.into());
    match source {
        "test_picture" => {}
        "webcam" => {
            if let Some(webcam) = webcam {
                params.insert("webcam".into(), webcam.into());
            }
        }
        "image" | "video" => {
            let path = path.ok_or_else(|| AppError::invalid("Choose a file"))?;
            params.insert("path".into(), path.into());
            if source == "video" {
                params.insert("repeat".into(), repeat.into());
            }
        }
        _ => return Err(AppError::invalid("Unknown camera source")),
    }
    Ok(params.into())
}

/// The picture or video the user picks; `None` when the dialog is closed.
#[tauri::command]
pub async fn pick_camera_file(app: AppHandle, video: bool) -> AppResult<Option<String>> {
    let (title, kind, extensions): (_, _, &[&str]) = if video {
        (
            "The cameras show this video",
            "Video",
            &["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv"],
        )
    } else {
        (
            "The cameras show this picture",
            "Pictures",
            &["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp"],
        )
    };
    let picked = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(kind, extensions)
        .add_filter("All files", &["*"]);
    let path = picked
        .blocking_pick_file()
        .and_then(|path| path.into_path().ok());
    Ok(path.map(|path| path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_source_takes_only_its_own_members() {
        let params = |source, webcam: Option<&str>, path: Option<&str>| {
            source_params(source, webcam.map(Into::into), path.map(Into::into), true)
        };
        let test = params("test_picture", Some("w"), Some("p")).unwrap();
        assert_eq!(test, json!({ "source": "test_picture" }));
        assert_eq!(
            params("webcam", Some("w"), None).unwrap(),
            json!({ "source": "webcam", "webcam": "w" })
        );
        assert_eq!(
            params("webcam", None, None).unwrap(),
            json!({ "source": "webcam" })
        );
        let image = params("image", None, Some("C:\\a.png")).unwrap();
        assert_eq!(image, json!({ "source": "image", "path": "C:\\a.png" }));
        let video = params("video", None, Some("C:\\a.mp4")).unwrap();
        assert_eq!(
            video,
            json!({ "source": "video", "path": "C:\\a.mp4", "repeat": true })
        );
        assert!(params("video", None, None).is_err());
        assert!(params("screen", None, None).is_err());
    }
}
