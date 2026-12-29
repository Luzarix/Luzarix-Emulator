// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The release catalog (`luz_catalog` 1.x) and pack manifests (`luz_pack` 1.x) as the download reads them
//! (`docs/packs.md`). Unknown members are ignored: a later minor only adds optional ones.

use serde::Deserialize;

use crate::error::{FetchError, Result};
use crate::http::{Http, sha256_hex};
use crate::sign::Keys;

/// Catalogs and manifests are small; anything larger is not one.
const DOCUMENT_LIMIT: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatalogDoc {
    pub luz_catalog: String,
    pub release: String,
    #[serde(default)]
    pub channel: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Item {
    /// `runtime` or `image`.
    pub kind: String,
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub platform: Platform,
    #[serde(default)]
    pub android: Option<ItemAndroid>,
    #[serde(default)]
    pub requires: Option<Requires>,
    pub manifest: String,
    pub manifest_sha256: String,
    pub size_bytes: u64,
    pub download_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Platform {
    #[serde(default)]
    pub os: Option<String>,
    pub arch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemAndroid {
    pub version: String,
    pub api_level: u32,
    #[serde(default)]
    pub variant: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Requires {
    #[serde(default)]
    pub runtime: Option<String>,
}

/// The members of `pack.json` a download needs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub kind: String,
    pub version: String,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub url: String,
    /// Of the installed file.
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub compression: Option<String>,
    #[serde(default)]
    pub download: Option<DownloadDoc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DownloadDoc {
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Part {
    pub url: String,
    pub sha256: String,
    pub size_bytes: u64,
}

/// A verified catalog and the folder its items' relative names resolve against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub doc: CatalogDoc,
    /// `<source>/download/v<release>/`: the release itself, so a newer `latest` cannot mix in.
    pub base: String,
}

/// `<source>/latest/download/catalog.json` (GitHub redirects it to the newest release's asset).
pub fn latest_url(source: &str) -> String {
    format!(
        "{}/latest/download/catalog.json",
        source.trim_end_matches('/')
    )
}

/// The download folder of release `release` under `source`.
pub fn release_base(source: &str, release: &str) -> String {
    format!("{}/download/v{release}/", source.trim_end_matches('/'))
}

/// `name` relative to the folder `base` (ending with `/`), or `name` itself when it is an address.
pub fn resolve(base: &str, name: &str) -> String {
    if name.starts_with("https://") || name.starts_with("http://") {
        name.to_string()
    } else {
        let folder = &base[..base.rfind('/').map_or(0, |i| i + 1)];
        format!("{folder}{name}")
    }
}

/// A downloaded manifest: where from, its bytes and signature as signed, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub url: String,
    pub bytes: Vec<u8>,
    pub signature: Vec<u8>,
    pub manifest: Manifest,
}

/// A signed document and its `<url>.minisig`, verified.
pub fn signed_document(http: &Http, keys: &Keys, url: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    let document = http.document(url, DOCUMENT_LIMIT)?;
    let signature = http.document(&format!("{url}.minisig"), 64 << 10)?;
    keys.verify(url, &document, &signature)?;
    Ok((document, signature))
}

/// The newest release's catalog of `source`, its signature verified.
pub fn fetch(http: &Http, keys: &Keys, source: &str) -> Result<Catalog> {
    let url = latest_url(source);
    let (bytes, _) = signed_document(http, keys, &url)?;
    let doc: CatalogDoc = serde_json::from_slice(&bytes)
        .map_err(|e| FetchError::format(&url, format!("not a catalog: {e}")))?;
    if !doc.luz_catalog.starts_with("1.") {
        return Err(FetchError::format(
            &url,
            format!("catalog format {} is not 1.x", doc.luz_catalog),
        ));
    }
    for item in &doc.items {
        check_id(&url, &item.id)?;
        check_id(&url, &item.version)?;
    }
    let base = release_base(source, &doc.release);
    Ok(Catalog { doc, base })
}

/// The manifest of `item`: its SHA-256 the catalog's, its own signature verified, its paths safe.
pub fn manifest(http: &Http, keys: &Keys, catalog: &Catalog, item: &Item) -> Result<Fetched> {
    let url = resolve(&catalog.base, &item.manifest);
    let (bytes, signature) = signed_document(http, keys, &url)?;
    if sha256_hex(&bytes) != item.manifest_sha256 {
        return Err(FetchError::mismatch(
            &url,
            "the manifest is not the one the catalog names",
        ));
    }
    let manifest: Manifest = serde_json::from_slice(&bytes)
        .map_err(|e| FetchError::format(&url, format!("not a pack manifest: {e}")))?;
    if manifest.id != item.id || manifest.version != item.version || manifest.kind != item.kind {
        return Err(FetchError::format(&url, "the manifest is of another pack"));
    }
    for file in &manifest.files {
        check_path(&url, &file.path)?;
    }
    Ok(Fetched {
        url,
        bytes,
        signature,
        manifest,
    })
}

/// An id or version that names a folder: `[a-z0-9][a-z0-9._-]*`, at most 64 characters, no `..`.
fn check_id(url: &str, id: &str) -> Result<()> {
    let ok = (1..=64).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
        && !id.contains("..");
    if ok {
        Ok(())
    } else {
        Err(FetchError::format(
            url,
            format!("`{id}` is not a valid id or version"),
        ))
    }
}

/// A relative path inside the pack (`docs/pack.schema.json`): `/`-separated, no `..`, no empty part.
pub fn check_path(url: &str, path: &str) -> Result<()> {
    let ok = !path.is_empty()
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/-".contains(c))
        && path != "pack.json"
        && !path.starts_with(".pull");
    if ok {
        Ok(())
    } else {
        Err(FetchError::format(
            url,
            format!("file path `{path}` leaves the pack"),
        ))
    }
}
