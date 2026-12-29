// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Access from other computers (ADR 0031): the service's `access.*`, which work over its pipe only. The token of
//! `add_token` goes to the window that shows it once; nothing here logs or keeps it.

use std::path::Path;

use luz_api::types::access::{
    AccessList, NetworkAccess, NetworkChoice, TokenAdded, TokenRequest,
};
use serde_json::{Value, json};
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::show_file::show_file;
use crate::state::AppState;

/// `None` with a service that cannot switch the network on (`access.set_network`).
#[tauri::command(async)]
pub fn access_list(state: State<'_, AppState>) -> AppResult<Option<AccessList>> {
    state.service.call("service.info", None)?;
    if !state.service.offers("access.set_network") {
        return Ok(None);
    }
    state.service.call_as("access.list", None).map(Some)
}

/// Switches the network on, over or off (`listen` absent): the choice replaces the whole `network` member.
#[tauri::command(async)]
pub fn set_network(state: State<'_, AppState>, choice: NetworkChoice) -> AppResult<NetworkAccess> {
    let params: Value = serde_json::to_value(choice)
        .map_err(|error| AppError::runtime(format!("access.set_network: {error}")))?;
    state.service.call_as("access.set_network", Some(params))
}

#[tauri::command(async)]
pub fn add_token(state: State<'_, AppState>, request: TokenRequest) -> AppResult<TokenAdded> {
    let params = serde_json::to_value(request)
        .map_err(|error| AppError::runtime(format!("access.add: {error}")))?;
    state.service.call_as("access.add", Some(params))
}

#[tauri::command(async)]
pub fn remove_token(state: State<'_, AppState>, name: String) -> AppResult<()> {
    state
        .service
        .call("access.remove", Some(json!({ "name": name })))?;
    Ok(())
}

/// Shows the service's own certificate in Explorer, selected. The path is the service's, not the window's.
#[tauri::command(async)]
pub fn show_certificate(state: State<'_, AppState>) -> AppResult<()> {
    let list: AccessList = state.service.call_as("access.list", None)?;
    let file = list
        .network
        .certificate_file
        .filter(|file| Path::new(file).is_file())
        .ok_or_else(|| AppError::not_found("There is no certificate file of the service"))?;
    Ok(show_file(Path::new(&file))?)
}
