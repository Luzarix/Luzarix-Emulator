// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The diagnostic file of a device (`devices.diagnose`, ADR 0045): the service makes it, the window shows it.

use std::path::Path;
use std::time::Duration;

use luz_api::types::diagnose::Diagnosis;
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::service::{app_error, connect};
use crate::show_file::show_file;

/// Longer than the service's own limit, which a trace of a slow device may use up.
const TIMEOUT: Duration = Duration::from_secs(6 * 60);
const TRACE_MS: u32 = 10_000;

/// On a connection of its own: the shared one would hold up every other call meanwhile.
#[tauri::command]
pub async fn diagnose_device(id: String, trace: bool, memory: bool) -> AppResult<Diagnosis> {
    let work = move || {
        let made = connect(&[])
            .and_then(|client| client.call_with_timeout("devices.diagnose", Some(params(&id, trace, memory)), TIMEOUT))
            .map_err(app_error)?;
        serde_json::from_value(made).map_err(|error| AppError::runtime(format!("devices.diagnose: {error}")))
    };
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| AppError::runtime(error.to_string()))?
}

fn params(id: &str, trace: bool, memory: bool) -> Value {
    let mut params = json!({ "device": id });
    if trace {
        params["trace"] = json!({ "duration_ms": TRACE_MS });
    }
    if memory {
        params["memory"] = json!(true);
    }
    params
}

/// Shows the file in its folder. Only a zip that is there.
#[tauri::command]
pub fn show_diagnosis(path: String) -> AppResult<()> {
    let file = Path::new(&path);
    if !file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("zip")) || !file.is_file() {
        return Err(AppError::not_found("The file is not there any more"));
    }
    Ok(show_file(file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_chosen_is_asked_for() {
        assert_eq!(params("d", false, false), json!({ "device": "d" }));
        let both = params("d", true, true);
        assert_eq!(both["trace"], json!({ "duration_ms": 10_000 }));
        assert_eq!(both["memory"], true);
        assert!(show_diagnosis("C:\\Windows\\notepad.exe".into()).is_err());
    }
}
