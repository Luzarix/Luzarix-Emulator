// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service log `luzd.log` in the data folder: one timestamped line per event.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static LOG: Mutex<Option<File>> = Mutex::new(None);

pub fn open(path: &Path) {
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(path)
        && let Ok(mut log) = LOG.lock()
    {
        *log = Some(file);
    }
}

pub fn line(text: &str) {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    if let Ok(mut log) = LOG.lock()
        && let Some(file) = log.as_mut()
    {
        let _ = writeln!(file, "{ms} {text}");
    }
}
