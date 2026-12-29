// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Installed runtime packs (`<data>/runtime-packs/<version>/pack.json`, `docs/packs.md`), the order of pack versions,
//! and which pack runs the devices (ADR 0028).

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Deserialize;

/// The role of the VM process in a runtime pack's manifest.
const VM_ROLE: &str = "luzvm";

/// One installed runtime pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPack {
    pub id: String,
    pub version: String,
    pub path: PathBuf,
    /// The VM process of the pack (its manifest's file with the role `luzvm`: crosvm with the Luzarix patches).
    pub crosvm: PathBuf,
    /// The installed files' sizes as the manifest states them.
    pub size_bytes: u64,
    pub installed_at_ms: u64,
}

/// Where the runtime pack of the devices comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeSource {
    /// `crosvm` of `settings.json`.
    Settings(PathBuf),
    /// `crosvm` of the development checkout's `local.json`.
    Development(PathBuf),
    /// The newest pack installed in this folder, looked up at every use: a device started after a `runtime.pull`
    /// takes the pulled pack, running devices keep theirs.
    Installed(PathBuf),
}

impl RuntimeSource {
    /// The crosvm devices start with now; everything else of the pack lies beside it. `None`: no pack is installed.
    pub fn crosvm(&self) -> Option<PathBuf> {
        match self {
            RuntimeSource::Settings(path) | RuntimeSource::Development(path) => Some(path.clone()),
            RuntimeSource::Installed(dir) => runtimes(dir).into_iter().next().map(|p| p.crosvm),
        }
    }

    /// The pack's folder and, when it has a manifest, its version.
    pub fn folder(&self) -> Option<(PathBuf, Option<String>)> {
        match self {
            RuntimeSource::Settings(path) | RuntimeSource::Development(path) => {
                let folder = path.parent()?.to_path_buf();
                let version = read(&folder).map(|pack| pack.version);
                Some((folder, version))
            }
            RuntimeSource::Installed(dir) => runtimes(dir)
                .into_iter()
                .next()
                .map(|pack| (pack.path, Some(pack.version))),
        }
    }
}

#[derive(Deserialize)]
struct Pack {
    id: String,
    kind: String,
    version: String,
    files: Vec<PackFile>,
}

#[derive(Deserialize)]
struct PackFile {
    #[serde(default)]
    path: String,
    #[serde(default)]
    role: String,
    size_bytes: u64,
}

/// The runtime packs under `dir`, newest version first; folders being pulled (`.pull-…`) are left out.
pub fn runtimes(dir: &Path) -> Vec<InstalledPack> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<InstalledPack> = entries
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|entry| read(&entry.path()))
        .collect();
    found.sort_by(|a, b| compare_versions(&b.version, &a.version));
    found
}

fn read(folder: &Path) -> Option<InstalledPack> {
    let manifest = folder.join("pack.json");
    let pack: Pack = serde_json::from_str(&fs::read_to_string(&manifest).ok()?).ok()?;
    if pack.kind != "runtime" {
        return None;
    }
    let vm = pack.files.iter().find(|file| file.role == VM_ROLE)?;
    let installed_at_ms = fs::metadata(&manifest)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    Some(InstalledPack {
        crosvm: folder.join(&vm.path),
        size_bytes: pack.files.iter().map(|f| f.size_bytes).sum(),
        id: pack.id,
        version: pack.version,
        path: folder.to_path_buf(),
        installed_at_ms,
    })
}

/// `runtime.features` of the pack in `folder` (`docs/packs.md`, `luz_pack` 1.3): what its programs can do that those
/// of an older pack cannot.
pub fn has_feature(folder: &Path, feature: &str) -> bool {
    pack_names(folder, "runtime", feature)
}

/// Whether `features` of the `part` (`runtime` or `android`) of the pack in `folder` has `feature`.
pub(crate) fn pack_names(folder: &Path, part: &str, feature: &str) -> bool {
    let pack = fs::read_to_string(folder.join("pack.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    pack.is_some_and(|pack| {
        pack[part]["features"]
            .as_array()
            .is_some_and(|features| features.iter().any(|name| name == feature))
    })
}

/// Pack versions compared as dotted numbers (`docs/packs.md`); a `-suffix` sorts before the plain version.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let split = |v: &str| -> (Vec<u64>, Option<String>) {
        let (numbers, suffix) = match v.split_once('-') {
            Some((n, s)) => (n.to_string(), Some(s.to_string())),
            None => (v.to_string(), None),
        };
        (
            numbers.split('.').map(|p| p.parse().unwrap_or(0)).collect(),
            suffix,
        )
    };
    let (a_numbers, a_suffix) = split(a);
    let (b_numbers, b_suffix) = split(b);
    a_numbers
        .cmp(&b_numbers)
        .then_with(|| match (a_suffix, b_suffix) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(x), Some(y)) => x.cmp(&y),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_dotted_numbers() {
        assert_eq!(
            compare_versions("2026.12.10", "2026.12.9"),
            Ordering::Greater
        );
        assert_eq!(compare_versions("0.1.0-dev", "0.1.0"), Ordering::Less);
        assert_eq!(compare_versions("0.2", "0.1.9"), Ordering::Greater);
        assert_eq!(compare_versions("1.0", "1.0"), Ordering::Equal);
    }

    #[test]
    fn a_pack_names_what_its_programs_can_do() {
        let root =
            std::env::temp_dir().join(format!("luz-library-features-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        assert!(!has_feature(&root, "memory_return"), "no manifest");
        fs::write(root.join("pack.json"), r#"{"luz_pack":"1.1"}"#).unwrap();
        assert!(!has_feature(&root, "memory_return"), "an older pack");
        let text = r#"{"luz_pack":"1.3","runtime":{"features":["memory_return"]}}"#;
        fs::write(root.join("pack.json"), text).unwrap();
        assert!(has_feature(&root, "memory_return") && !has_feature(&root, "other"));
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn the_newest_installed_pack_is_taken_as_soon_as_it_is_there() {
        let root = std::env::temp_dir().join(format!("luz-library-packs-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let source = RuntimeSource::Installed(root.clone());
        assert_eq!(source.crosvm(), None);
        let install = |folder: &str, version: &str, kind: &str| {
            let pack = root.join(folder);
            fs::create_dir_all(&pack).unwrap();
            let text = format!(
                r#"{{"id":"runtime-windows-x86_64","kind":"{kind}","version":"{version}","files":[
                {{"path":"bin/crosvm.exe","role":"luzvm","size_bytes":3}},{{"path":"a.dll","role":"library","size_bytes":4}}]}}"#
            );
            fs::write(pack.join("pack.json"), text).unwrap();
        };
        install("0.1.9", "0.1.9", "runtime");
        assert_eq!(source.crosvm(), Some(root.join("0.1.9/bin/crosvm.exe")));
        install(".pull-runtime-windows-x86_64-0.3.0", "0.3.0", "runtime");
        install("9.0.0", "9.0.0", "image");
        install("0.1.10", "0.1.10", "runtime");
        assert_eq!(source.crosvm(), Some(root.join("0.1.10/bin/crosvm.exe")));
        let versions: Vec<String> = runtimes(&root).into_iter().map(|p| p.version).collect();
        assert_eq!(versions, ["0.1.10", "0.1.9"]);
        assert_eq!(runtimes(&root)[0].size_bytes, 7);
        fs::remove_dir_all(root).ok();
    }
}
