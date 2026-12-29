// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Commands of the user's own images from a recipe (ADR 0033, `docs/recipe.md`): the example written into an empty
//! folder, the check, the build and its cancel. The service reads the recipe and makes the layer (`layers.*`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use luz_api::types::layers::LayerInfo;
use luz_api::types::recipes::RecipeReport;
use luz_api_client::{RpcError, recipe_example};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};
use crate::service::{self, app_error};
use crate::state::AppState;

/// Reading the apps of a large recipe; a build may also wait for another client's one.
const LIMIT: Duration = Duration::from_secs(60 * 60);

/// A refused check or build: the service's kind (`cancelled`, `busy`, …) and, for a recipe with refusals, its lines.
#[derive(Debug, Serialize)]
pub struct RecipeError {
    kind: String,
    message: String,
    detail: Option<String>,
}

impl From<RpcError> for RecipeError {
    fn from(error: RpcError) -> RecipeError {
        let detail = error.error.as_ref().and_then(|e| e["data"]["detail"].as_str());
        let detail = detail.map(str::to_string);
        let kind = error.kind.clone();
        RecipeError { kind, message: app_error(error).message, detail }
    }
}

fn failed(message: impl ToString) -> RecipeError {
    RecipeError { kind: "runtime".into(), message: message.to_string(), detail: None }
}

/// The folder the user picks; `None` when the dialog is closed.
#[tauri::command]
pub async fn pick_recipe_folder(app: AppHandle, empty: bool) -> AppResult<Option<String>> {
    let title = if empty { "Empty folder for a new recipe" } else { "Folder with recipe.json" };
    let picked = app.dialog().file().set_title(title).blocking_pick_folder();
    Ok(picked.and_then(|path| path.into_path().ok()).map(|path| path.to_string_lossy().into_owned()))
}

/// Writes the example recipe into the empty `folder`.
#[tauri::command]
pub fn new_recipe(folder: String) -> AppResult<()> {
    write_example(&PathBuf::from(folder))
}

fn write_example(folder: &Path) -> AppResult<()> {
    if fs::read_dir(folder)?.next().is_some() {
        return Err(AppError::invalid("Choose an empty folder: nothing is written over"));
    }
    Ok(recipe_example::write(folder)?)
}

/// A call about a recipe on a connection of its own, off the UI thread.
async fn call(method: &'static str, params: Value) -> Result<Value, RecipeError> {
    let work = move || Ok(service::connect(&[])?.call_with_timeout(method, Some(params), LIMIT)?);
    tauri::async_runtime::spawn_blocking(work).await.map_err(failed)?
}

#[tauri::command]
pub async fn check_recipe(path: String, image: Option<String>) -> Result<RecipeReport, RecipeError> {
    let report = call("layers.check", params(path, None, image)).await?;
    serde_json::from_value(report).map_err(failed)
}

/// Builds the layer; its progress comes as `layer-progress` events whose `path` is the folder. The build lives as long
/// as this call's connection.
#[tauri::command]
pub async fn build_recipe(path: String, name: Option<String>, image: Option<String>) -> Result<LayerInfo, RecipeError> {
    let layer = call("layers.build", params(path, name, image)).await?;
    serde_json::from_value(layer).map_err(failed)
}

fn params(path: String, name: Option<String>, image: Option<String>) -> Value {
    let mut params = json!({ "path": path });
    if let Some(name) = name {
        params["name"] = json!(name);
    }
    if let Some(image) = image {
        params["image"] = json!(image);
    }
    params
}

#[tauri::command(async)]
pub fn cancel_recipe(state: State<'_, AppState>, path: String) -> AppResult<()> {
    state.service.call("layers.build_cancel", Some(json!({ "path": path })))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_goes_into_an_empty_folder_only() {
        let folder = std::env::temp_dir().join(format!("manager-recipe-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        write_example(&folder).unwrap();
        assert!(folder.join(recipe_example::RECIPE).is_file());
        assert!(write_example(&folder).is_err());
        fs::remove_dir_all(&folder).unwrap();
        assert!(write_example(&folder).is_err(), "no folder");
    }

    #[test]
    fn what_is_left_out_is_not_sent() {
        assert_eq!(params("C:/r".into(), None, None), json!({ "path": "C:/r" }));
        let all = params("C:/r".into(), Some("Mine".into()), Some("img".into()));
        assert_eq!(all, json!({ "path": "C:/r", "name": "Mine", "image": "img" }));
    }
}
