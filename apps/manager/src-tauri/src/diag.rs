// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The manager's own log: `<data folder>/manager.log`, one line per event (device states, errors).
//! The devices keep their own logs in their folders (`runtime.jsonl`, `crosvm.log`, `serial.log`).

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static FILE: OnceLock<Mutex<PathBuf>> = OnceLock::new();
/// The log starts over when it grows past this size.
const LIMIT: u64 = 4 * 1024 * 1024;

pub fn init(path: PathBuf) {
    let _ = FILE.set(Mutex::new(path));
}

pub fn log(target: &str, message: impl AsRef<str>) {
    let Some(path) = FILE.get().and_then(|path| path.lock().ok().map(|path| path.clone())) else {
        return;
    };
    let fresh = std::fs::metadata(&path).is_ok_and(|meta| meta.len() > LIMIT);
    let file = OpenOptions::new().create(true).append(!fresh).write(true).truncate(fresh).open(&path);
    if let Ok(mut file) = file {
        let millis = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let _ = writeln!(file, "{millis} {target}: {}", message.as_ref());
    }
}
