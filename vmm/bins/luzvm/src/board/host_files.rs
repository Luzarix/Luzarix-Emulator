// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The files of this computer a transfer reads (ADR 0032), checked before the guest hears of them: an absolute path to
//! a regular file, and for an installation an APK.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, Prefix};

use luz_agent::transfer::Source;
use luz_control::protocol::{ErrorKind, ErrorObject};

/// Bytes of a name in the device; the filesystem takes 255 and a number may be added.
const NAME_LIMIT: usize = 240;
/// Archives of an app's APKs, which are not read yet.
const ARCHIVES: [&str; 3] = ["apks", "xapk", "apkm"];

fn error(kind: ErrorKind, message: impl Into<String>, detail: &str) -> ErrorObject {
    ErrorObject::new(kind, message).with_detail(detail)
}

fn not_apk(name: &str, why: &str) -> ErrorObject {
    let message = format!("{name}: {why}");
    error(ErrorKind::InvalidParams, message, "not_apk")
}

/// A path to a file of a disk or a share: not a pipe or a device of the system.
fn on_a_disk(path: &Path) -> bool {
    let prefix = match path.components().next() {
        Some(Component::Prefix(prefix)) => Some(prefix.kind()),
        _ => None,
    };
    let device = matches!(prefix, Some(Prefix::DeviceNS(_) | Prefix::Verbatim(_)));
    path.is_absolute() && !device
}

/// The regular file at `path`, opened, with the name it goes by.
pub fn open(path: &str) -> Result<Source, ErrorObject> {
    let file_path = Path::new(path);
    if !on_a_disk(file_path) {
        let message = format!("{path}: not an absolute path to a file");
        return Err(ErrorObject::new(ErrorKind::InvalidParams, message));
    }
    let name = file_path.file_name().and_then(|name| name.to_str());
    let name = name.ok_or_else(|| {
        let message = format!("{path}: the file has no readable name");
        ErrorObject::new(ErrorKind::InvalidParams, message)
    })?;
    let missing = |e: std::io::Error| {
        let message = format!("{name}: {e}");
        ErrorObject::new(ErrorKind::NotFound, message)
    };
    // Asked before opening: opening something that is not a file can do things of its own.
    let irregular = || {
        let message = format!("{name}: not a regular file");
        ErrorObject::new(ErrorKind::InvalidParams, message)
    };
    if !fs::metadata(file_path).map_err(missing)?.is_file() {
        return Err(irregular());
    }
    let file = File::open(file_path).map_err(missing)?;
    let metadata = file.metadata().map_err(missing)?;
    if !metadata.is_file() {
        return Err(irregular());
    }
    Ok(Source {
        name: name.to_string(),
        size: metadata.len(),
        bytes: Box::new(file),
    })
}

/// The APK at `path`: by its name and its first bytes.
pub fn open_apk(path: &str) -> Result<Source, ErrorObject> {
    let extension = Path::new(path).extension();
    let extension = extension
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ARCHIVES.contains(&extension.as_str()) {
        let message = "archives of APKs (.apks, .xapk, .apkm) are not supported yet";
        return Err(error(ErrorKind::NotSupported, message, "archive"));
    }
    let source = open(path)?;
    if extension != "apk" {
        return Err(not_apk(&source.name, "not an .apk file"));
    }
    let mut start = [0u8; 2];
    // Read on a handle of its own: the source stays at its start.
    let read = File::open(path).and_then(|mut file| file.read_exact(&mut start));
    if read.is_err() || start != *b"PK" {
        return Err(not_apk(&source.name, "the file is not an APK"));
    }
    Ok(source)
}

/// `name`, cut to what the device's filesystem takes, its extension kept.
pub fn device_name(name: &str) -> String {
    if name.len() <= NAME_LIMIT {
        return name.to_string();
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if extension.len() < 16 => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    let mut end = NAME_LIMIT - extension.len();
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", &stem[..end.min(stem.len())])
}

#[cfg(test)]
#[path = "host_files_tests.rs"]
mod tests;
