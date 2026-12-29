// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device <device> diagnose` (ADR 0045): the service makes the bundle, this program shows what is in it and copies it
//! where the user wants it.

use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, done, failure};
use crate::args_diagnose::Diagnose;

/// Longer than the service takes for a minute of trace and the logs of a busy device.
const LIMIT: Duration = Duration::from_secs(10 * 60);

pub fn run(client: &Client, device: &str, wanted: &Diagnose) -> Result<Done, RpcError> {
    let mut params = json!({ "device": device, "memory": wanted.memory });
    if let Some(seconds) = wanted.trace_seconds {
        params["trace"] = json!({ "duration_ms": seconds * 1000 });
    }
    let mut made = client.call_with_timeout("devices.diagnose", Some(params), LIMIT)?;
    if let Some(folder) = &wanted.out {
        let bundle = made["path"].as_str().unwrap_or_default();
        let copy = copy(Path::new(bundle), folder)
            .map_err(|e| failure("resource", &format!("{}: {e}", folder.display())))?;
        made["path"] = json!(copy);
    }
    let text = text(&made);
    Ok(done(made, text))
}

fn copy(bundle: &Path, folder: &Path) -> std::io::Result<String> {
    let name = bundle.file_name().ok_or(std::io::ErrorKind::NotFound)?;
    fs::create_dir_all(folder)?;
    let target = std::path::absolute(folder)?.join(name);
    fs::copy(bundle, &target)?;
    Ok(target.to_string_lossy().into_owned())
}

/// The file, everything in it and everything that is not: whoever sends it on sees first what it shows.
fn text(made: &Value) -> String {
    let of = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let mut text = format!("{} ({})", of(&made["path"]), size(&made["size_bytes"]));
    for file in made["files"].as_array().into_iter().flatten() {
        let _ = write!(
            text,
            "\n  {:<40} {:>10}",
            of(&file["name"]),
            size(&file["size_bytes"])
        );
    }
    let left_out = made["left_out"].as_array().into_iter().flatten();
    for (index, gap) in left_out.enumerate() {
        if index == 0 {
            text.push_str("\nleft out:");
        }
        let _ = write!(text, "\n  {}: {}", of(&gap["name"]), of(&gap["reason"]));
    }
    text
}

fn size(bytes: &Value) -> String {
    let bytes = bytes.as_u64().unwrap_or(0);
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KiB", bytes >> 10),
        _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
    }
}
