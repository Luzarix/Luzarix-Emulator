// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The APKs of an installed package, for "refresh a layer from a device": the host reads the files of
//! apps that updated themselves on the device and builds a new layer from them.
//!
//! - `package.files {package}` → `{package, updated, files: [{name, size}]}`: the APKs of the package's active
//!   install (`pm path`: `base.apk` and its splits); `updated` when they are in `/data/app` (an update over the
//!   system copy).
//! - `package.read {package, file, offset?, length?}` → `{data (base64), eof}`: a part of one of those files, at most
//!   256 KiB. Only the paths `pm path` names for that package are read.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use serde_json::{Value, json};

use crate::ops::{Outcome, checked, run, text};

const CHUNK_LIMIT: u64 = 256 * 1024;

fn package_name(params: &Value) -> Result<&str, (&'static str, String)> {
    checked(text(params, "package")?, "package", |c| c.is_ascii_alphanumeric() || "._".contains(c))
}

/// The APK paths of the package's active install.
fn paths(package: &str) -> Result<Vec<String>, (&'static str, String)> {
    let listed = run("/system/bin/pm", &["path", package]).map_err(|_| ("not_found", format!("no package {package}")))?;
    let paths = parse_paths(&listed);
    if paths.is_empty() {
        return Err(("not_found", format!("no package {package}")));
    }
    Ok(paths)
}

/// `package:<path>` lines of `pm path`.
pub fn parse_paths(listed: &str) -> Vec<String> {
    listed.lines().filter_map(|line| line.trim().strip_prefix("package:")).map(str::to_owned).collect()
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn files(params: &Value) -> Outcome {
    let package = package_name(params)?;
    let paths = paths(package)?;
    let mut files = Vec::new();
    for path in &paths {
        let size = std::fs::metadata(path).map_err(|e| ("internal_error", format!("{path}: {e}")))?.len();
        files.push(json!({"name": file_name(path), "size": size}));
    }
    Ok(json!({"package": package, "updated": paths.iter().all(|p| p.starts_with("/data/app/")), "files": files}))
}

pub fn read(params: &Value) -> Outcome {
    let package = package_name(params)?;
    let wanted = text(params, "file")?;
    let offset = params.get("offset").and_then(Value::as_u64).unwrap_or(0);
    let length = params.get("length").and_then(Value::as_u64).unwrap_or(CHUNK_LIMIT).min(CHUNK_LIMIT);
    let paths = paths(package)?;
    let path = paths.iter().find(|p| file_name(p) == wanted)
        .ok_or_else(|| ("not_found", format!("{package} has no file {wanted}")))?;
    let mut file = File::open(path).map_err(|e| ("internal_error", format!("{path}: {e}")))?;
    let size = file.metadata().map_err(|e| ("internal_error", e.to_string()))?.len();
    file.seek(SeekFrom::Start(offset.min(size))).map_err(|e| ("internal_error", e.to_string()))?;
    let mut data = Vec::with_capacity(length as usize);
    file.take(length).read_to_end(&mut data).map_err(|e| ("internal_error", e.to_string()))?;
    Ok(json!({"data": base64(&data), "eof": offset + data.len() as u64 >= size}))
}

/// Standard base64 with padding (RFC 4648).
pub fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let bytes = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let triple = (u32::from(bytes[0]) << 16) | (u32::from(bytes[1]) << 8) | u32::from(bytes[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(triple >> (18 - 6 * i) & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pm_path_lines_become_paths() {
        let listed = "package:/data/app/~~a1/com.google.android.gms-b2/base.apk\n\
                      package:/data/app/~~a1/com.google.android.gms-b2/split_config.x86_64.apk\n";
        let paths = parse_paths(listed);
        assert_eq!(paths.len(), 2);
        assert_eq!(file_name(&paths[1]), "split_config.x86_64.apk");
    }

    #[test]
    fn base64_matches_the_rfc_examples() {
        for (plain, encoded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(plain.as_bytes()), encoded);
        }
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(files(&json!({"package": "a b"})).unwrap_err().0, "invalid_params");
        assert_eq!(read(&json!({"package": "com.x", "file": 3})).unwrap_err().0, "invalid_params");
    }
}
