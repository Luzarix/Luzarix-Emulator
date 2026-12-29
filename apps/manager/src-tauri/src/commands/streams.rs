// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A device's screen sent to a WHIP server (`stream.*` of lea/1, ADR 0023). A stream belongs to the connection that
//! started it: the manager's call connection lives as long as the manager, so a stream ends with "Stop stream", with
//! its device or with the manager. The states arrive as `stream-state` events.

use luz_api::types::stream::{StreamInfo, StreamList};
use luz_api_client::RpcError;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::service::app_error;
use crate::state::AppState;

/// What the stream dialog asks for; empty fields take the service's defaults.
#[derive(Debug, Deserialize)]
pub struct StreamDraft {
    pub url: String,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub fps: Option<u8>,
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    #[serde(default)]
    pub sound: bool,
    /// Left out for H.264, the service's default.
    #[serde(default)]
    pub codec: Option<String>,
}

/// Why a stream did not start. `detail`: `sound` when the device cannot give it, `codec` when nothing here encodes it.
#[derive(Debug, Serialize)]
pub struct Refused {
    message: String,
    detail: Option<String>,
}

impl From<AppError> for Refused {
    fn from(error: AppError) -> Refused {
        Refused { message: error.message, detail: None }
    }
}

impl From<RpcError> for Refused {
    fn from(error: RpcError) -> Refused {
        let detail = error.error.as_ref().and_then(|e| e["data"]["detail"].as_str()).map(str::to_string);
        Refused { detail, message: app_error(error).message }
    }
}

#[tauri::command(async)]
pub fn start_stream(state: State<'_, AppState>, id: String, draft: StreamDraft) -> Result<StreamInfo, Refused> {
    let answer = state.service.request("stream.start", Some(start_params(&id, draft)?))?;
    serde_json::from_value(answer).map_err(|error| AppError::from(error).into())
}

#[tauri::command(async)]
pub fn stop_stream(state: State<'_, AppState>, stream: String) -> AppResult<()> {
    state.service.call("stream.stop", Some(json!({ "stream": stream })))?;
    Ok(())
}

/// Every stream of the service, from any program.
#[tauri::command(async)]
pub fn streams(state: State<'_, AppState>) -> AppResult<Vec<StreamInfo>> {
    let list: StreamList = state.service.call_as("stream.list", None)?;
    Ok(list.streams)
}

fn start_params(id: &str, draft: StreamDraft) -> AppResult<serde_json::Value> {
    let url = draft.url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(AppError::invalid("The address must start with http:// or https://"));
    }
    let mut params = json!({ "device": id, "url": url });
    if let Some(token) = draft.token.as_deref().map(str::trim).filter(|token| !token.is_empty()) {
        params["token"] = json!(token);
    }
    if let Some(fps) = draft.fps {
        params["fps"] = json!(fps);
    }
    if let Some(bitrate) = draft.bitrate_kbps {
        params["bitrate_kbps"] = json!(bitrate);
    }
    if draft.sound {
        params["sound"] = json!(true);
    }
    if let Some(codec) = draft.codec.filter(|codec| codec != "h264") {
        params["codec"] = json!(codec);
    }
    Ok(params)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(url: &str, token: Option<&str>) -> StreamDraft {
        StreamDraft { url: url.into(), token: token.map(Into::into), fps: None, bitrate_kbps: Some(2500), sound: false, codec: None }
    }

    #[test]
    fn params_take_only_what_was_given() {
        let params = start_params("d1", draft(" http://127.0.0.1:8889/p/whip ", Some("  "))).unwrap();
        assert_eq!(params, json!({ "device": "d1", "url": "http://127.0.0.1:8889/p/whip", "bitrate_kbps": 2500 }));
        let params = start_params("d1", draft("https://ingest.example/whip", Some("secret"))).unwrap();
        assert_eq!(params["token"], "secret");
        assert!(params.get("sound").is_none());
        let with = StreamDraft { sound: true, ..draft("https://ingest.example/whip", None) };
        assert_eq!(start_params("d1", with).unwrap()["sound"], true);
        let codec = |name: &str| StreamDraft { codec: Some(name.into()), ..draft("https://ingest.example/whip", None) };
        assert_eq!(start_params("d1", codec("hevc")).unwrap()["codec"], "hevc");
        assert!(start_params("d1", codec("h264")).unwrap().get("codec").is_none());
    }

    #[test]
    fn an_address_must_be_http() {
        assert!(start_params("d1", draft("rtmp://example/live", None)).is_err());
    }
}
