// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of image import (ADR 0013): the user's Android build, picked in a dialog, copied and test-booted by the
//! service; an image no device uses can be deleted. Prepared disks (ADR 0029): made, cancelled and deleted here.

use std::fs::File;
use std::io::Read;
use std::time::Duration;

use luz_api::types::images::ImageInfo;
use luz_api_client::RpcError;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};
use crate::service::{self, app_error};
use crate::state::AppState;

/// Copying gigabytes and a first boot take minutes.
const IMPORT_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// The service bounds each step of a preparation itself: this only ends a call that nothing will answer.
const PREPARE_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

/// A failed preparation as the interface shows it: the service's kind (`cancelled`, `busy`, `resource`, …).
#[derive(Debug, Serialize)]
pub struct PrepareError {
    kind: String,
    message: String,
}

impl From<RpcError> for PrepareError {
    fn from(error: RpcError) -> PrepareError {
        PrepareError {
            kind: error.kind.clone(),
            message: app_error(error).message,
        }
    }
}

/// A folder (runtime image or Cuttlefish images) or a file; `None` when the dialog is closed.
#[tauri::command]
pub async fn pick_image(app: AppHandle, folder: bool) -> AppResult<Option<String>> {
    let dialog = app.dialog().file().set_title("Android image to import");
    // A whole build as a folder or `.zip`; a system image alone as `.img`, `.gz` or `.zip`.
    let picked = if folder {
        dialog.blocking_pick_folder()
    } else {
        dialog
            .add_filter("Android image", &["zip", "img", "gz"])
            .blocking_pick_file()
    };
    Ok(picked
        .and_then(|path| path.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned()))
}

/// Imports and test-boots the image on its own connection; progress comes as `image-import-progress` events.
/// `None`: the file is a system image alone and `base`, the installed image it goes over, is to be chosen. The
/// service finds that out before it writes anything, so it is asked without one first.
#[tauri::command]
pub async fn import_image(path: String, base: Option<String>) -> AppResult<Option<ImageInfo>> {
    let client = service::connect(&[]).map_err(app_error)?;
    let asked = base.is_none();
    let mut params = json!({ "path": path });
    if let Some(base) = base {
        params["base"] = json!(base);
    }
    match client.call_with_timeout("images.import", Some(params), IMPORT_TIMEOUT) {
        Ok(result) => serde_json::from_value(result)
            .map(Some)
            .map_err(|error| AppError::runtime(format!("images.import: {error}"))),
        // A file the service cannot unpack is said at once, not after a base was chosen for it.
        Err(error) if asked && needs_base(&error) => match packed_otherwise(&path) {
            Some(packing) => Err(AppError::invalid(format!(
                "The image cannot be imported: the file is packed with {packing}: unpack it first (7-Zip)"
            ))),
            None => Ok(None),
        },
        Err(error) => Err(app_error(error)),
    }
}

/// The packing of a file that is neither a plain image, `gz` nor `zip`, by its first bytes.
fn packed_otherwise(path: &str) -> Option<&'static str> {
    let mut head = [0u8; 6];
    File::open(path).ok()?.read_exact(&mut head).ok()?;
    match head {
        [0xFD, b'7', b'z', b'X', b'Z', 0] => Some("xz"),
        [0x28, 0xB5, 0x2F, 0xFD, ..] => Some("zstd"),
        [b'7', b'z', 0xBC, 0xAF, ..] => Some("7z"),
        _ => None,
    }
}

/// The service names the parameter that is missing (ADR 0047).
fn needs_base(error: &RpcError) -> bool {
    error.kind == "invalid_params" && detail(error) == Some("base")
}

fn detail(error: &RpcError) -> Option<&str> {
    error.error.as_ref().and_then(|e| e["data"]["detail"].as_str())
}

/// A refused deletion with what stands in its way: the ids of the images made of this one.
fn in_the_way(error: RpcError) -> AppError {
    let names = detail(&error).filter(|_| error.kind == "conflict").map(str::to_string);
    let mut shown = app_error(error);
    if let Some(names) = names {
        shown.message = format!("{}: {names}", shown.message);
    }
    shown
}

#[tauri::command(async)]
pub fn delete_image(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state
        .service
        .request("images.delete", Some(json!({ "image": id })))
        .map_err(in_the_way)?;
    Ok(())
}

/// Does the image's first boot once for its next devices. The preparation lives as long as this call's connection;
/// its progress comes as `image-prepare-progress` events.
#[tauri::command]
pub async fn prepare_image(image: String, again: bool) -> Result<(), PrepareError> {
    tauri::async_runtime::spawn_blocking(move || {
        let params = json!({ "image": image, "again": again });
        service::connect(&[])?.call_with_timeout(
            "images.prepare",
            Some(params),
            PREPARE_TIMEOUT,
        )?;
        Ok(())
    })
    .await
    .map_err(|error| PrepareError {
        kind: "runtime".into(),
        message: error.to_string(),
    })?
}

/// Ends a running preparation, whoever asked for it.
#[tauri::command(async)]
pub fn cancel_prepare_image(state: State<'_, AppState>, image: String) -> AppResult<()> {
    state
        .service
        .call("images.prepare_cancel", Some(json!({ "image": image })))?;
    Ok(())
}

/// Devices made from the prepared disk stay.
#[tauri::command(async)]
pub fn delete_prepared_image(state: State<'_, AppState>, image: String) -> AppResult<()> {
    state
        .service
        .call("images.prepared_delete", Some(json!({ "image": image })))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(kind: &str, detail: &str) -> RpcError {
        let mut error = RpcError::transport("other images are made of it");
        error.kind = kind.into();
        error.error = Some(json!({ "data": { "detail": detail } }));
        error
    }

    #[test]
    fn a_base_is_asked_for_when_the_service_wants_one() {
        assert!(needs_base(&refused("invalid_params", "base")));
        assert!(!needs_base(&refused("invalid_params", "the system is for arm64, the board needs x86_64")));
        assert!(!needs_base(&refused("not_found", "base")));
    }

    #[test]
    fn a_refused_deletion_names_the_images_in_the_way() {
        let shown = in_the_way(refused("conflict", "my-android"));
        assert_eq!(shown.message, "Other images are made of it: my-android");
        let other = in_the_way(refused("busy", "my-android"));
        assert_eq!(other.message, "Other images are made of it");
    }

    #[test]
    fn a_packing_the_service_cannot_unpack_is_told_by_the_first_bytes() {
        let path = std::env::temp_dir().join(format!("luz-packing-{}.img", std::process::id()));
        let told = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            packed_otherwise(path.to_str().unwrap())
        };
        assert_eq!(told(&[0xFD, b'7', b'z', b'X', b'Z', 0, 1]), Some("xz"));
        assert_eq!(told(&[0x28, 0xB5, 0x2F, 0xFD, 0, 0]), Some("zstd"));
        assert_eq!(told(&[b'7', b'z', 0xBC, 0xAF, 0, 0]), Some("7z"));
        assert_eq!(told(b"PK zip file"), None);
        assert_eq!(told(b"ab"), None);
        let _ = std::fs::remove_file(&path);
    }
}
