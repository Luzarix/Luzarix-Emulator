// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `pack.json` of an imported image (`docs/packs.md`, `luz_pack` 1.3) and its import marker. An imported image
//! is never downloaded: its file URLs are under the reserved `.invalid` domain, its licence is the user's content.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::MARKER;
use crate::source::Source;

fn role(path: &str) -> &'static str {
    match path {
        "kernel" => "kernel",
        "vendor_ramdisk" | "generic_ramdisk" => "initramfs",
        "img/super.img" => "super",
        "img/userdata.img" => "userdata",
        _ if path.starts_with("img/vbmeta") => "vbmeta",
        _ => "other",
    }
}

fn sha256(path: &Path, hashed: &mut dyn FnMut(u64)) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 4 << 20];
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        hashed(n as u64);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Files of the folder, relative with `/`, sorted; empty ones left out (a pack file has a size).
fn files(dir: &Path) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    for top in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = top.file_name().to_string_lossy().into_owned();
        if top.path().is_dir() {
            for inner in fs::read_dir(top.path()).into_iter().flatten().flatten() {
                let size = inner.metadata().map_or(0, |m| m.len());
                found.push((
                    format!("{name}/{}", inner.file_name().to_string_lossy()),
                    size,
                ));
            }
        } else {
            found.push((name, top.metadata().map_or(0, |m| m.len())));
        }
    }
    found.retain(|(_, size)| *size > 0);
    found.sort();
    found
}

/// What the pack says of the image.
pub struct About<'a> {
    pub id: &'a str,
    pub android: &'a str,
    pub api_level: u32,
    /// The name of the user's file or folder.
    pub source: &'a str,
    pub features: Vec<String>,
    /// The parts of an image put together here (ADR 0047).
    pub made_of: Option<Value>,
}

/// `android.features` of the folder's own `pack.json` (an image our pipeline built keeps what it supports).
pub fn source_features(from: &Source) -> Vec<String> {
    let Source::Runtime(dir) = from else {
        return Vec::new();
    };
    let text = fs::read_to_string(dir.join("pack.json")).ok();
    let pack = text.and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let features = pack.map(|mut pack| pack["android"]["features"].take());
    features
        .and_then(|features| serde_json::from_value(features).ok())
        .unwrap_or_default()
}

pub fn source_name(from: &Source) -> String {
    let (Source::Runtime(path) | Source::Images(path) | Source::Archive(path)) = from;
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Writes `pack.json` and the import marker into `dir`; `progress` gets `index` while the files are hashed.
pub fn write(dir: &Path, about: &About, progress: &mut dyn FnMut(&str, u8)) -> Result<(), String> {
    let About {
        id,
        android,
        source,
        ..
    } = about;
    let list = files(dir);
    let total = list.iter().map(|(_, size)| size).sum::<u64>().max(1);
    let mut done = 0u64;
    let mut entries = Vec::new();
    for (path, size) in &list {
        let digest = sha256(&dir.join(path), &mut |n| {
            done += n;
            progress("index", (done * 100 / total).min(100) as u8);
        })?;
        entries.push(json!({ "path": path, "role": role(path), "url": format!("https://imported.invalid/{id}/{path}"),
                             "sha256": digest, "size_bytes": size }));
    }
    let mut android_member = json!({ "version": android, "api_level": about.api_level, "variant": "none",
        "source": { "branch": "imported", "target": "imported", "build_id": id }, "signed_with": "unknown" });
    if !about.features.is_empty() {
        android_member["features"] = json!(about.features);
    }
    let mut pack = json!({
        "luz_pack": "1.3", "id": id, "kind": "image", "version": "1.0",
        "description": format!("Android {android} x86_64, imported by the user from {source}"),
        "platform": { "arch": "x86_64" }, "lvb": { "major": 1, "minor_min": 1, "minor_max": 1 },
        "requires": { "runtime": "0.1.0" }, "android": android_member, "files": entries,
        "licenses": [{ "spdx": "NOASSERTION", "components": ["the user's own content"] }],
    });
    if let Some(made_of) = &about.made_of {
        pack["made_of"] = made_of.clone();
    }
    let text = serde_json::to_string_pretty(&pack).map_err(|e| e.to_string())?;
    fs::write(dir.join("pack.json"), text + "\n").map_err(|e| e.to_string())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let marker = json!({ "source": source, "imported_at_ms": now });
    fs::write(dir.join(MARKER), marker.to_string() + "\n").map_err(|e| e.to_string())
}
