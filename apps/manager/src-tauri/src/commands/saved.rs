// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Sleep and snapshots (lea/1 1.9, ADR 0040). Saving and loading take a minute on a busy computer: every call has
//! a connection of its own, so that the shared one is not held up. The user asked for it here, so a device another
//! program created is included (`force`), as with Stop.

use std::time::Duration;

use luz_api::types::snapshots::{SnapshotInfo, SnapshotList};
use luz_api_client::RpcError;
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::service::{app_error, connect};

const TIMEOUT: Duration = Duration::from_secs(10 * 60);

async fn request(method: &'static str, params: Value) -> AppResult<Result<Value, RpcError>> {
    let work = move || connect(&[]).and_then(|client| client.call_with_timeout(method, Some(params), TIMEOUT));
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::runtime(error.to_string()))
}

fn shown(error: RpcError) -> AppError {
    if error.kind == "busy" {
        return AppError::state("Still working on the last request");
    }
    app_error(error)
}

async fn call(method: &'static str, params: Value) -> AppResult<Value> {
    request(method, params).await?.map_err(shown)
}

fn device(id: &str) -> Value {
    json!({ "device": id, "force": true })
}

fn snapshot(id: &str, name: &str) -> Value {
    json!({ "device": id, "name": name, "force": true })
}

/// `None`: asleep. `Some`: the service's reason why this device cannot be saved while it runs.
#[tauri::command]
pub async fn suspend_device(id: String) -> AppResult<Option<String>> {
    match request("devices.suspend", device(&id)).await? {
        Ok(_) => Ok(None),
        Err(error) if error.kind == "not_supported" => Ok(Some(app_error(error).message)),
        Err(error) => Err(shown(error)),
    }
}

#[tauri::command]
pub async fn list_snapshots(id: String) -> AppResult<Vec<SnapshotInfo>> {
    let value = call("snapshots.list", json!({ "device": id })).await?;
    serde_json::from_value::<SnapshotList>(value)
        .map(|list| list.snapshots)
        .map_err(|error| AppError::runtime(format!("snapshots.list: {error}")))
}

#[tauri::command]
pub async fn save_snapshot(id: String, name: String) -> AppResult<()> {
    call("snapshots.save", snapshot(&id, &name)).await.map(drop)
}

#[tauri::command]
pub async fn load_snapshot(id: String, name: String) -> AppResult<()> {
    call("snapshots.load", snapshot(&id, &name)).await.map(drop)
}

#[tauri::command]
pub async fn delete_snapshot(id: String, name: String) -> AppResult<()> {
    call("snapshots.delete", snapshot(&id, &name)).await.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_service_is_said_in_words() {
        let mut error = RpcError::transport("another call works on the files");
        error.kind = "busy".into();
        assert_eq!(shown(error).message, "Still working on the last request");
    }
}
