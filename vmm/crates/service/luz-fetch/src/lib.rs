// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Downloads of the `luzd` service (ADR 0026, ADR 0028, `docs/packs.md`): the newest release's signed catalog,
//! a pack's signed manifest, its files resumed with `Range`, joined from parts, zstd decoded and checked against
//! their SHA-256, installed by renaming a verified staging folder into place. No processes, no service state:
//! the caller (`luz-server`) decides where packs go and keeps one pull per item.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod error;
pub mod http;
pub mod install;
#[cfg(feature = "loopback")]
pub mod loopback;
pub mod sign;
mod unpack;
pub mod visit;

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use catalog::{Catalog, Item};
use error::{FetchError, Result};
use http::Http;
use install::{Progress, Stage};
use luz_library::runtimes::compare_versions;
use sign::Keys;

/// Downloads from one source with one set of trusted keys.
pub struct Fetcher {
    http: Http,
    keys: Keys,
    source: String,
}

impl Fetcher {
    /// `source` is the setting `download.source`; `extra_keys` the setting `download.trusted_keys`.
    pub fn new(source: &str, extra_keys: &[String]) -> Result<Fetcher> {
        http::check_address(source)?;
        Ok(Fetcher {
            http: Http::new(),
            keys: Keys::with(extra_keys)?,
            source: source.trim_end_matches('/').to_string(),
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// The newest release's catalog, verified.
    pub fn catalog(&self) -> Result<Catalog> {
        catalog::fetch(&self.http, &self.keys, &self.source)
    }

    /// Installs `item` of `catalog` as the folder `target`: staged in `.pull-<id>-<version>` next to it, renamed
    /// into place once every file is verified (an older `target` is replaced).
    pub fn pull(
        &self,
        catalog: &Catalog,
        item: &Item,
        target: &Path,
        cancel: &AtomicBool,
        progress: Progress,
    ) -> Result<()> {
        progress(Stage::Manifest, 0, 1);
        let fetched = catalog::manifest(&self.http, &self.keys, catalog, item)?;
        progress(Stage::Manifest, 1, 1);
        let staging = staging_folder(target, item);
        install::stage(&self.http, &fetched, &staging, cancel, progress)?;
        progress(Stage::Install, 0, 1);
        install::commit(&staging, target)?;
        progress(Stage::Install, 1, 1);
        Ok(())
    }
}

/// Where a pull of `item` into `target` stages its files.
pub fn staging_folder(target: &Path, item: &Item) -> PathBuf {
    target.with_file_name(format!(".pull-{}-{}", item.id, item.version))
}

/// The item of `kind` the catalog lists: `id` when given (any id otherwise), `version` when given (the newest
/// otherwise); `platform` (`os`, `arch`) narrows runtime packs to this host.
pub fn find<'a>(
    catalog: &'a Catalog,
    kind: &str,
    id: Option<&str>,
    version: Option<&str>,
    platform: Option<(&str, &str)>,
) -> Result<&'a Item> {
    catalog
        .doc
        .items
        .iter()
        .filter(|item| item.kind == kind && id.is_none_or(|id| item.id == id))
        .filter(|item| version.is_none_or(|v| item.version == v))
        .filter(|item| {
            platform.is_none_or(|(os, arch)| {
                item.platform.os.as_deref() == Some(os) && item.platform.arch == arch
            })
        })
        .max_by(|a, b| compare_versions(&a.version, &b.version).then(Ordering::Equal))
        .ok_or_else(|| {
            let what = id.unwrap_or(kind);
            let version = version.map(|v| format!(" {v}")).unwrap_or_default();
            FetchError::format(
                &catalog.base,
                format!("the release {} has no {what}{version}", catalog.doc.release),
            )
        })
}
