// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Installed images: one folder per image under the images folder, described by its `pack.json`
//! (`docs/packs.md`) and its optional `wallpapers.json`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use luz_api::types::common::Arch;
use luz_api::types::images::{BootCheck, ImageInfo, ImageSource, MadeOf};
use serde::Deserialize;

use crate::runtimes::{compare_versions, pack_names};

/// Marker file of an image the user imported (`images.import`).
const IMPORTED_MARKER: &str = "imported.json";

/// An installed image and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub info: ImageInfo,
    pub path: PathBuf,
    /// Which of `info.wallpapers` a new device gets by chance: the calm ones, on which the icons are easy to see.
    pub calm_wallpapers: Vec<String>,
}

#[derive(Deserialize)]
struct Pack {
    kind: String,
    version: String,
    #[serde(default)]
    description: String,
    platform: PackPlatform,
    android: PackAndroid,
    #[serde(default)]
    made_of: Option<MadeOf>,
    files: Vec<PackFile>,
}

#[derive(Deserialize)]
struct PackPlatform {
    arch: String,
}

#[derive(Deserialize)]
struct PackAndroid {
    version: String,
    api_level: u32,
    variant: String,
    #[serde(default)]
    features: Vec<String>,
}

#[derive(Deserialize)]
struct PackFile {
    size_bytes: u64,
}

/// `android.features` of the image in `folder` (`docs/packs.md`): what it can do that older ones cannot.
pub fn has_feature(folder: &Path, feature: &str) -> bool {
    pack_names(folder, "android", feature)
}

/// Ids of the images that have the board of the image `base` (ADR 0047).
pub fn made_of(images_dir: &Path, base: &str) -> Vec<String> {
    let images = scan(images_dir).into_iter().map(|image| image.info);
    let on_it = images.filter(|info| info.made_of.as_ref().is_some_and(|m| m.base == base));
    on_it.map(|info| info.id).collect()
}

/// Whether the agent of this project is in the image. Only of an image made of a user's system image is it known that it
/// is not (ADR 0047); any other is asked.
pub fn has_agent(info: &ImageInfo) -> bool {
    info.made_of.is_none() || info.features.iter().any(|feature| feature == "agent")
}

/// Whether the image in `folder` is known to have no agent.
pub fn lacks_agent(folder: &Path) -> bool {
    read(folder).is_some_and(|image| !has_agent(&image.info))
}

/// The import marker (ADR 0013): its test boot report, when the image was checked.
#[derive(Deserialize)]
struct Marker {
    #[serde(default)]
    check: Option<BootCheck>,
}

#[derive(Deserialize)]
struct WallpaperCatalog {
    variants: Vec<String>,
    #[serde(default)]
    calm: Vec<String>,
}

impl WallpaperCatalog {
    /// The calm ones that the image has; all of them for an image that names none.
    fn calm(&self) -> Vec<String> {
        let mut calm = self.calm.clone();
        calm.retain(|variant| self.variants.contains(variant));
        if calm.is_empty() {
            calm.clone_from(&self.variants);
        }
        calm
    }
}

/// Every installed image, newest version first.
pub fn scan(images_dir: &Path) -> Vec<Image> {
    let Ok(entries) = fs::read_dir(images_dir) else {
        return Vec::new();
    };
    let mut images: Vec<Image> = entries
        .filter_map(Result::ok)
        // `.pull-…` and `.old-…`: a download under way (ADR 0028).
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|entry| read(&entry.path()))
        .collect();
    images.sort_by(|a, b| {
        compare_versions(&b.info.version, &a.info.version).then_with(|| b.info.id.cmp(&a.info.id))
    });
    images
}

/// The image `id` or `id@version` (`ImageSelector`); without a version the newest installed one.
pub fn find(images_dir: &Path, selector: &str) -> Option<Image> {
    let (id, version) = match selector.split_once('@') {
        Some((id, version)) => (id, Some(version)),
        None => (selector, None),
    };
    scan(images_dir)
        .into_iter()
        .find(|image| image.info.id == id && version.is_none_or(|v| image.info.version == v))
}

/// Keeps the test boot report of an imported image in its marker.
pub fn record_check(folder: &Path, check: &BootCheck) -> std::io::Result<()> {
    let path = folder.join(IMPORTED_MARKER);
    let mut marker: serde_json::Value = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    marker["check"] = serde_json::to_value(check).map_err(std::io::Error::other)?;
    fs::write(path, marker.to_string() + "\n")
}

fn read(folder: &Path) -> Option<Image> {
    let pack: Pack =
        serde_json::from_str(&fs::read_to_string(folder.join("pack.json")).ok()?).ok()?;
    if pack.kind != "image" {
        return None;
    }
    let wallpapers = fs::read_to_string(folder.join("wallpapers.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<WallpaperCatalog>(&text).ok())
        .map(|catalog| (catalog.calm(), catalog.variants));
    let (calm_wallpapers, wallpapers) = wallpapers.unwrap_or_default();
    let installed_at_ms = fs::metadata(folder.join("pack.json"))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    let info = ImageInfo {
        id: folder.file_name()?.to_string_lossy().into_owned(),
        version: pack.version,
        android: pack.android.version,
        api_level: pack.android.api_level,
        arch: if pack.platform.arch == "arm64" {
            Arch::Arm64
        } else {
            Arch::X86_64
        },
        variant: pack.android.variant,
        features: pack.android.features,
        description: pack.description,
        source: if folder.join(IMPORTED_MARKER).is_file() {
            ImageSource::Imported
        } else {
            ImageSource::Catalog
        },
        check: fs::read_to_string(folder.join(IMPORTED_MARKER))
            .ok()
            .and_then(|text| serde_json::from_str::<Marker>(&text).ok())
            .and_then(|marker| marker.check),
        size_bytes: pack.files.iter().map(|file| file.size_bytes).sum(),
        wallpapers,
        prepared: None,
        made_of: pack.made_of,
        devices: 0,
        installed_at_ms,
    };
    Some(Image {
        info,
        path: folder.to_path_buf(),
        calm_wallpapers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wallpaper_by_chance_is_a_calm_one() {
        let calm = |text: &str| {
            serde_json::from_str::<WallpaperCatalog>(text)
                .unwrap()
                .calm()
        };
        let named =
            r#"{"variants":["aurora","flow","horizon"],"calm":["horizon","aurora","gone"]}"#;
        assert_eq!(calm(named), ["horizon", "aurora"]);
        assert_eq!(
            calm(r#"{"variants":["aurora","flow"]}"#),
            ["aurora", "flow"]
        );
        assert_eq!(calm(r#"{"variants":["flow"],"calm":["gone"]}"#), ["flow"]);
    }

    #[test]
    fn reads_packs_and_selects_by_version() {
        let root = std::env::temp_dir().join(format!("luz-library-images-{}", std::process::id()));
        for (name, version) in [("android-17-x86_64-luz", "2026.12.6"), ("other", "1")] {
            let image = root.join(name);
            fs::create_dir_all(&image).unwrap();
            let pack = format!(
                r#"{{"kind":"image","version":"{version}","platform":{{"arch":"x86_64"}},
                "android":{{"version":"17","api_level":37,"variant":"luz"}},"files":[{{"size_bytes":10}},{{"size_bytes":5}}]}}"#
            );
            fs::write(image.join("pack.json"), pack).unwrap();
        }
        fs::write(
            root.join("android-17-x86_64-luz/wallpapers.json"),
            r#"{"variants":["aurora"]}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("not-an-image")).unwrap();
        fs::create_dir_all(root.join(".pull-other-2")).unwrap();
        fs::copy(
            root.join("other/pack.json"),
            root.join(".pull-other-2/pack.json"),
        )
        .unwrap();
        let images = scan(&root);
        assert_eq!(images.len(), 2);
        let luz = find(&root, "android-17-x86_64-luz@2026.12.6").unwrap();
        assert_eq!(luz.info.size_bytes, 15);
        assert_eq!(luz.info.wallpapers, ["aurora"]);
        assert_eq!(luz.calm_wallpapers, ["aurora"]);
        assert!(find(&root, "android-17-x86_64-luz@1.0").is_none());
        assert!(find(&root, "../x").is_none());
        assert!(luz.info.made_of.is_none() && !lacks_agent(&luz.path));
        for (features, lacks) in [("", true), (r#""agent""#, false)] {
            let made = root.join("made");
            fs::create_dir_all(&made).unwrap();
            let pack = format!(
                r#"{{"kind":"image","version":"1.0","platform":{{"arch":"x86_64"}},"files":[],
                "android":{{"version":"17","api_level":37,"variant":"none","features":[{features}]}},
                "made_of":{{"base":"other","base_version":"1","system":"system.img","build":"X"}}}}"#
            );
            fs::write(made.join("pack.json"), pack).unwrap();
            assert_eq!(lacks_agent(&made), lacks);
        }
        assert_eq!(made_of(&root, "other"), ["made"]);
        assert!(made_of(&root, "made").is_empty());
        fs::remove_dir_all(root).ok();
    }
}
