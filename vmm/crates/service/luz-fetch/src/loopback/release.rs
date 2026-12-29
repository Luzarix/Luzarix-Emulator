// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A release as the release tool lays it out (ADR 0028): assets named `<id>-<version>.<file>`, zstd, parts,
//! a signed manifest per pack and a signed `catalog.json`, all under `/releases/download/v0.1.0/`.

use ruzstd::encoding::{CompressionLevel, compress_to_vec};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Server, TestKey};

const FOLDER: &str = "/releases/download/v0.1.0/";

/// The path of an asset of the release on the server.
pub fn asset_path(asset: &str) -> String {
    format!("{FOLDER}{asset}")
}

/// How a file is published.
#[derive(Clone, Copy)]
pub enum Packing {
    Plain,
    Zstd,
    /// zstd, split into parts of this many bytes.
    Parts(usize),
}

pub struct Pack {
    pub kind: &'static str,
    pub id: &'static str,
    pub version: &'static str,
    pub files: Vec<(&'static str, Vec<u8>, Packing)>,
}

pub fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Bytes that compress but are not all alike.
pub fn content(size: usize, seed: u8) -> Vec<u8> {
    (0..size)
        .map(|i| ((i / 7) as u8).wrapping_mul(31).wrapping_add(seed) ^ (i % 3) as u8)
        .collect()
}

fn role(path: &str) -> &'static str {
    match path {
        "crosvm.exe" => "luzvm",
        "kernel" => "kernel",
        _ => "other",
    }
}

fn publish_file(server: &Server, pack: &Pack, path: &str, data: &[u8], packing: Packing) -> Value {
    let asset = format!("{}-{}.{}", pack.id, pack.version, path.replace('/', "_"));
    let mut entry = json!({ "path": path, "role": role(path), "sha256": sha256(data), "size_bytes": data.len() });
    match packing {
        Packing::Plain => {
            server.put(&format!("{FOLDER}{asset}"), data.to_vec());
            entry["url"] = json!(asset);
        }
        Packing::Zstd | Packing::Parts(_) => {
            let packed = compress_to_vec(data, CompressionLevel::Fastest);
            let name = format!("{asset}.zst");
            entry["url"] = json!(name);
            entry["compression"] = json!("zstd");
            entry["download"] = json!({ "sha256": sha256(&packed), "size_bytes": packed.len() });
            if let Packing::Parts(size) = packing {
                let mut parts = Vec::new();
                for (n, chunk) in packed.chunks(size).enumerate() {
                    let part = format!("{name}.{:03}", n + 1);
                    server.put(&format!("{FOLDER}{part}"), chunk.to_vec());
                    parts.push(
                        json!({ "url": part, "sha256": sha256(chunk), "size_bytes": chunk.len() }),
                    );
                }
                entry["download"]["parts"] = json!(parts);
            } else {
                server.put(&format!("{FOLDER}{name}"), packed);
            }
        }
    }
    entry
}

/// Publishes `packs` with a catalog signed by `key`; returns the source (`download.source`). `edit` may change
/// a manifest before it is signed (a wrong digest).
pub fn publish(
    server: &Server,
    key: &TestKey,
    packs: &[Pack],
    edit: &dyn Fn(&mut Value),
) -> String {
    let mut items = Vec::new();
    for pack in packs {
        let files: Vec<Value> = pack
            .files
            .iter()
            .map(|(path, data, packing)| publish_file(server, pack, path, data, *packing))
            .collect();
        let mut manifest = json!({ "luz_pack": "1.2", "id": pack.id, "kind": pack.kind, "version": pack.version,
            "platform": { "os": "windows", "arch": "x86_64" }, "lvb": { "major": 1, "minor_min": 1, "minor_max": 1 },
            "files": files, "licenses": [{ "spdx": "Apache-2.0", "components": ["test"] }] });
        if pack.kind == "image" {
            manifest["platform"] = json!({ "arch": "x86_64" });
            manifest["android"] = json!({ "version": "17", "api_level": 37, "variant": "none" });
        }
        edit(&mut manifest);
        let bytes = serde_json::to_vec_pretty(&manifest).expect("manifest");
        let name = format!("{}-{}.pack.json", pack.id, pack.version);
        server.put(&format!("{FOLDER}{name}"), bytes.clone());
        server.put(&format!("{FOLDER}{name}.minisig"), key.sign(&bytes));
        let size: usize = pack.files.iter().map(|(_, data, _)| data.len()).sum();
        let mut item = json!({ "kind": pack.kind, "id": pack.id, "version": pack.version,
            "platform": { "os": "windows", "arch": "x86_64" }, "manifest": name, "manifest_sha256": sha256(&bytes),
            "size_bytes": size, "download_bytes": size });
        if pack.kind == "image" {
            item["android"] = json!({ "version": "17", "api_level": 37, "variant": "none" });
            item["platform"] = json!({ "arch": "x86_64" });
            item["requires"] = json!({ "runtime": "0.1.0" });
        }
        items.push(item);
    }
    let catalog =
        json!({ "luz_catalog": "1.0", "release": "0.1.0", "channel": "dev", "items": items });
    let bytes = serde_json::to_vec_pretty(&catalog).expect("catalog");
    server.put(&format!("{FOLDER}catalog.json"), bytes.clone());
    server.put(&format!("{FOLDER}catalog.json.minisig"), key.sign(&bytes));
    format!("{}/releases", server.url)
}
