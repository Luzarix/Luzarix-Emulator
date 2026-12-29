// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `graphics.json` of the cache folder: what the functional check said per (GPU, driver, gfxstream build), and
//! the incidents of lost GPUs (ADR 0021). The file's format is shared with the runtime this one replaces.

use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::Serialize;
use serde_json::{Map, Value, json, ser::PrettyFormatter};

use crate::gpu::Gpu;

pub const FILE: &str = "graphics.json";
const LOSS_KEY: &str = "losses:";
pub const LOSS_WINDOW_MS: i64 = 30 * 60 * 1000;
const SAME_INCIDENT_MS: i64 = 60 * 1000;

/// The key of `gpu` under the backend as it is now: another driver or another build of it is checked again.
pub fn key(gpu: &Gpu, backend: &Path) -> io::Result<String> {
    let stat = fs::metadata(backend)?;
    let built = stat
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    Ok(format!(
        "{:04x}:{:04x}:{}:{}:{built}",
        gpu.vendor_id,
        gpu.device_id,
        gpu.driver,
        stat.len()
    ))
}

fn entries(folder: &Path) -> Map<String, Value> {
    let text = fs::read_to_string(folder.join(FILE)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// The entry kept under `key`.
pub fn kept(folder: &Path, key: &str) -> Option<Value> {
    entries(folder).remove(key)
}

/// Writes one entry (to a file aside first; concurrent writers lose at most an entry). A cache that cannot be
/// written is no error: the check runs again next time.
pub fn keep(folder: &Path, key: &str, entry: Value) {
    let _ = write(folder, key, entry);
}

fn write(folder: &Path, key: &str, entry: Value) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut all = entries(folder);
    all.insert(key.to_string(), entry);
    let mut bytes = Vec::new();
    let mut serializer =
        serde_json::Serializer::with_formatter(&mut bytes, PrettyFormatter::with_indent(b" "));
    all.serialize(&mut serializer)?;
    let staged = folder.join(format!("{FILE}.{}", std::process::id()));
    fs::write(&staged, bytes)?;
    fs::rename(&staged, folder.join(FILE))
}

/// Times (ms) of the incidents of the GPU of `key` in the 30 minutes before `now_ms`, oldest first.
pub fn recent_losses(folder: &Path, key: &str, now_ms: i64) -> Vec<i64> {
    let entry = kept(folder, &format!("{LOSS_KEY}{key}")).unwrap_or_default();
    let times = entry.get("at_ms").and_then(Value::as_array);
    times
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .filter(|at| (0..LOSS_WINDOW_MS).contains(&(now_ms - at)))
        .collect()
}

/// Notes a loss at `now_ms`; losses less than a minute apart are one incident (an adapter reset ends every GPU
/// device at once). Returns the incidents of the last 30 minutes, this one included.
pub fn record_loss(folder: &Path, key: &str, now_ms: i64) -> usize {
    let mut incidents = recent_losses(folder, key, now_ms);
    if incidents
        .last()
        .is_none_or(|last| now_ms - last >= SAME_INCIDENT_MS)
    {
        incidents.push(now_ms);
        keep(
            folder,
            &format!("{LOSS_KEY}{key}"),
            json!({ "at_ms": incidents }),
        );
    }
    incidents.len()
}
