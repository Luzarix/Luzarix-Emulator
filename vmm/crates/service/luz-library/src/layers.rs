// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The user's layers (ADR 0012): one folder per layer under `<data>/layers/`, holding `layer.img` and
//! `layer.json` (its `LayerInfo`; `devices` is counted by the service, never stored).

use std::fs;
use std::path::{Path, PathBuf};

use luz_api::types::layers::{LayerId, LayerInfo};

/// Files of a layer's folder.
pub const IMAGE: &str = "layer.img";
pub const MANIFEST: &str = "layer.json";

/// A layer and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub info: LayerInfo,
    pub path: PathBuf,
}

impl Layer {
    pub fn image(&self) -> PathBuf {
        self.path.join(IMAGE)
    }
}

fn read(folder: &Path) -> Option<Layer> {
    let info: LayerInfo =
        serde_json::from_str(&fs::read_to_string(folder.join(MANIFEST)).ok()?).ok()?;
    let id_matches = folder
        .file_name()
        .is_some_and(|name| name.to_string_lossy() == info.id.0);
    (id_matches && folder.join(IMAGE).is_file()).then(|| Layer {
        info,
        path: folder.to_path_buf(),
    })
}

/// Every complete layer, by id.
pub fn scan(layers_dir: &Path) -> Vec<Layer> {
    let mut layers: Vec<Layer> = fs::read_dir(layers_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| read(&entry.path()))
        .collect();
    layers.sort_by(|a, b| a.info.id.0.cmp(&b.info.id.0));
    layers
}

pub fn find(layers_dir: &Path, id: &str) -> Option<Layer> {
    scan(layers_dir)
        .into_iter()
        .find(|layer| layer.info.id.0 == id)
}

/// Writes `layer.json` into the layer's folder; with it the layer is complete.
pub fn store(layers_dir: &Path, info: &LayerInfo) -> std::io::Result<()> {
    let mut stored = info.clone();
    stored.devices = 0;
    let text = serde_json::to_string_pretty(&stored).map_err(std::io::Error::other)?;
    fs::write(layers_dir.join(&info.id.0).join(MANIFEST), text + "\n")
}

/// A free id from a name: lowercase letters, digits and `-`; `-2`, `-3`… when taken (or the folder exists).
pub fn free_id(layers_dir: &Path, name: &str) -> LayerId {
    let mut slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    slug = slug
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    slug.truncate(48);
    if slug.is_empty() || !slug.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        slug.insert_str(0, "layer");
    }
    let taken =
        |id: &str| layers_dir.join(id).exists() || layers_dir.join(format!("{id}.work")).exists();
    let mut id = slug.clone();
    let mut n = 2;
    while taken(&id) {
        id = format!("{slug}-{n}");
        n += 1;
    }
    LayerId(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use luz_api::types::common::Arch;
    use luz_api::types::layers::{LayerKind, LayerSource};

    fn info(id: &str) -> LayerInfo {
        LayerInfo {
            id: LayerId(id.into()),
            name: "Google services".into(),
            kind: LayerKind::GoogleServices,
            arch: Arch::X86_64,
            api_level: 37,
            partitions: vec!["product".into()],
            packages: vec!["com.google.android.gms".into()],
            added_permissions: 4,
            source: LayerSource {
                name: "gapps.zip".into(),
                sha256: None,
            },
            size_bytes: 4096,
            devices: 3,
            added_at_ms: 1,
            recipe: None,
        }
    }

    #[test]
    fn layers_are_stored_found_and_named() {
        let root = std::env::temp_dir().join(format!("luz-library-layers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let id = free_id(&root, "Google services!");
        assert_eq!(id.0, "google-services");
        fs::create_dir_all(root.join(&id.0)).unwrap();
        assert_eq!(free_id(&root, "Google services").0, "google-services-2");
        assert!(scan(&root).is_empty(), "no image yet");
        fs::write(root.join(&id.0).join(IMAGE), b"x").unwrap();
        store(&root, &info(&id.0)).unwrap();
        let found = find(&root, "google-services").unwrap();
        assert_eq!(found.info.devices, 0);
        assert_eq!(free_id(&root, "???").0, "layer");
        fs::remove_dir_all(root).ok();
    }
}
