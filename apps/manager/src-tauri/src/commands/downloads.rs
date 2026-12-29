// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of the first run (lea/1 1.8, ADR 0028): what is missing and the pulls of it. Each call has its own
//! connection to the service, off the UI thread: a pull lasts as long as the download and nothing may wait for it.

use std::time::Duration;

use luz_api::types::catalog::{Catalog, CatalogItem, RuntimeInfo, RuntimeList};
use luz_api::types::images::{ImageInfo, ImageList};
use luz_api_client::RpcError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::downloads::plan::{self, Host, Installed};
use crate::service;

/// Gigabytes on a slow line.
const PULL_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

/// A failed download call as the interface shows it: the service's kind (`download`, `cancelled`, `busy`, …) and
/// the address it was about.
#[derive(Debug, Serialize)]
pub struct DownloadError {
    kind: String,
    message: String,
    address: Option<String>,
}

impl From<RpcError> for DownloadError {
    fn from(error: RpcError) -> DownloadError {
        let address = error
            .error
            .as_ref()
            .filter(|_| error.kind == "download")
            .and_then(|body| body["data"]["detail"].as_str())
            .map(str::to_string);
        DownloadError {
            kind: error.kind,
            message: error.message,
            address,
        }
    }
}

/// What the first-run view shows. Nothing missing: no items, no problems, no error.
#[derive(Debug, Default, Serialize)]
pub struct FirstRun {
    needs_runtime: bool,
    needs_image: bool,
    /// Where the catalog came from and its release; empty without a catalog.
    source: String,
    release: String,
    /// To pull, in this order.
    items: Vec<CatalogItem>,
    problems: Vec<String>,
    /// The catalog could not be downloaded or trusted.
    unreachable: Option<DownloadError>,
}

async fn call<T: DeserializeOwned + Send + 'static>(
    method: &'static str,
    params: Option<Value>,
    timeout: Duration,
) -> Result<T, DownloadError> {
    tauri::async_runtime::spawn_blocking(move || {
        let result = service::connect(&[])?.call_with_timeout(method, params, timeout)?;
        serde_json::from_value(result).map_err(|error| {
            RpcError {
                kind: "runtime".into(),
                message: format!("{method}: {error}"),
                error: None,
            }
            .into()
        })
    })
    .await
    .map_err(|error| {
        DownloadError::from(RpcError {
            kind: "runtime".into(),
            message: error.to_string(),
            error: None,
        })
    })?
}

/// `runtime.list`, `images.list` and, only when something is missing, `catalog.list` (`refresh`: download it again).
#[tauri::command]
pub async fn first_run(refresh: bool) -> Result<FirstRun, DownloadError> {
    let runtimes: RuntimeList = call("runtime.list", None, CALL_TIMEOUT).await?;
    let images: ImageList = call("images.list", None, CALL_TIMEOUT).await?;
    let installed = Installed {
        runtime_in_use: runtimes.in_use.is_some(),
        runtime_version: runtimes.in_use.and_then(|pack| pack.version),
        images: images.images.len(),
    };
    let mut view = FirstRun {
        needs_runtime: installed.needs_runtime(),
        needs_image: installed.needs_image(),
        ..FirstRun::default()
    };
    if !view.needs_runtime && !view.needs_image {
        return Ok(view);
    }
    match call::<Catalog>(
        "catalog.list",
        Some(json!({ "refresh": refresh })),
        CALL_TIMEOUT,
    )
    .await
    {
        Ok(catalog) => {
            let choice = plan::choose(&catalog.items, &installed, Host::current());
            view.source = catalog.source;
            view.release = catalog.release;
            view.items = choice.items;
            view.problems = choice.problems;
        }
        Err(error) if error.kind == "download" => view.unreachable = Some(error),
        Err(error) => return Err(error),
    }
    Ok(view)
}

#[tauri::command]
pub async fn runtime_pull(version: String) -> Result<RuntimeInfo, DownloadError> {
    call(
        "runtime.pull",
        Some(json!({ "version": version })),
        PULL_TIMEOUT,
    )
    .await
}

#[tauri::command]
pub async fn images_pull(image: String, version: String) -> Result<ImageInfo, DownloadError> {
    call(
        "images.pull",
        Some(json!({ "image": image, "version": version })),
        PULL_TIMEOUT,
    )
    .await
}

/// `item` as `pull.progress` names it (`<id>@<version>`).
#[tauri::command]
pub async fn pull_cancel(item: String) -> Result<(), DownloadError> {
    call::<Value>("pull.cancel", Some(json!({ "item": item })), CALL_TIMEOUT)
        .await
        .map(|_| ())
}
