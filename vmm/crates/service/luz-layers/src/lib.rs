// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Layers of the `luzd` service (ADR 0012): a user's package of system apps → a read-only erofs image the guest puts
//! under `product` and `system_ext` at boot, or a recipe of the user (ADR 0033). A layer lives in its own folder:
//! `layer.img` and `layer.json`.

#![forbid(unsafe_code)]

pub mod allowlist;
pub mod apk;
pub mod erofs;
pub mod package;
pub mod recipe;
pub mod refresh;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

/// Partitions a layer may add to, in the order the guest mounts them.
pub const PARTITIONS: [&str; 2] = ["product", "system_ext"];
/// The label of every file of a layer: what `product` and `system_ext` files are.
pub const LABEL: &str = "u:object_r:system_file:s0";
/// The app whose presence makes a layer one of Google services.
pub const GOOGLE_SERVICES: &str = "com.google.android.gms";
/// File names inside a layer's folder.
pub const IMAGE: &str = "layer.img";
pub const MANIFEST: &str = "layer.json";

/// What a build produced; the service stores it as `layer.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub arch: Option<String>,
    pub api_level: u32,
    pub partitions: Vec<String>,
    pub packages: Vec<String>,
    pub added_permissions: u32,
    pub google_services: bool,
    pub source_name: String,
    pub source_sha256: Option<String>,
    pub size_bytes: u64,
    pub added_at_ms: u64,
    /// Set for a layer made from a recipe.
    pub recipe: Option<RecipeParts>,
}

/// What a layer made from a recipe does besides adding files (ADR 0033).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecipeParts {
    /// The image it was made for, when one was named.
    pub image: Option<String>,
    /// Folders of the image's apps the device does not have, as `product/app/Calendar`.
    pub removed: Vec<String>,
    /// What the device applies by itself: `properties`, `settings`, `scripts`, `apps`.
    pub setup: Vec<String>,
}

fn sha256(path: &Path) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Builds the layer of the package at `source` into the folder `dir` (created; a sibling `.work` folder holds
/// the unpacked files meanwhile). `progress` gets the stage (`read`, `check`, `build`) and a percentage.
pub fn build(
    source: &Path,
    dir: &Path,
    progress: &mut dyn FnMut(&str, u8),
) -> Result<Built, String> {
    let work = dir.with_extension("work");
    let _ = fs::remove_dir_all(&work);
    let tree = work.join("tree");
    fs::create_dir_all(&tree).map_err(|e| e.to_string())?;
    let result = build_in(source, dir, &work, progress);
    let _ = fs::remove_dir_all(&work);
    result
}

fn build_in(
    source: &Path,
    dir: &Path,
    work: &Path,
    progress: &mut dyn FnMut(&str, u8),
) -> Result<Built, String> {
    let tree = work.join("tree");
    let target = package::stage(source, &tree, work, &mut |p| progress("read", p))?;
    progress("check", 0);
    let partitions: Vec<String> = PARTITIONS
        .iter()
        .filter(|p| tree.join(p).is_dir())
        .map(|p| (*p).to_string())
        .collect();
    if partitions.is_empty() {
        return Err("the package has no files for product or system_ext".into());
    }
    let mut packages = BTreeSet::new();
    let mut added_permissions = 0;
    for partition in &partitions {
        let completion = allowlist::complete(&tree.join(partition))?;
        added_permissions += completion.added.values().map(Vec::len).sum::<usize>() as u32;
        packages.extend(completion.packages);
    }
    progress("build", 0);
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let summary = erofs::build(&tree, &dir.join(IMAGE), LABEL).map_err(|e| e.to_string())?;
    progress("build", 100);
    let source_sha256 = if source.is_file() {
        Some(sha256(source)?)
    } else {
        None
    };
    let added_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    Ok(Built {
        arch: target.arch,
        api_level: target.api_level.unwrap_or(0),
        partitions,
        google_services: packages.contains(GOOGLE_SERVICES),
        packages: packages.into_iter().collect(),
        added_permissions,
        source_name: source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        source_sha256,
        size_bytes: summary.size_bytes,
        added_at_ms,
        recipe: None,
    })
}
