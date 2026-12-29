// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a user imports (ADR 0013, "Layouts"): a runtime image folder, a Cuttlefish target-images folder or its
//! archive. Each gives its `.img` files; a runtime folder also has the files direct boot reads.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Images the runtime's OS disk is made of (the Cuttlefish disk layout); `userdata` is optional.
pub const REQUIRED_IMAGES: [&str; 8] = [
    "boot",
    "init_boot",
    "vendor_boot",
    "vbmeta",
    "vbmeta_system",
    "vbmeta_system_dlkm",
    "vbmeta_vendor_dlkm",
    "super",
];
/// The files of a runtime image folder besides `img/`.
pub const RUNTIME_FILES: [&str; 5] = [
    "kernel",
    "vendor_ramdisk",
    "generic_ramdisk",
    "bootconfig.txt",
    "cmdline.txt",
];

const ALONE: &str = "a system image alone needs `base`, the installed image whose board it gets";

/// Why a path is no whole build, in one sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoBuild {
    /// It can only be a system image alone, which needs a base (ADR 0047).
    Alone(String),
    Other(String),
}

impl From<String> for NoBuild {
    fn from(message: String) -> NoBuild {
        NoBuild::Other(message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A runtime image folder: the files direct boot reads and `img/`.
    Runtime(PathBuf),
    /// A folder of Cuttlefish target images.
    Images(PathBuf),
    /// A Cuttlefish target-images archive (`*-img-*.zip`).
    Archive(PathBuf),
}

fn has_images(dir: &Path) -> bool {
    ["boot", "vendor_boot", "super"]
        .iter()
        .all(|name| dir.join(format!("{name}.img")).is_file())
}

impl Source {
    pub fn detect(path: &Path) -> Result<Source, NoBuild> {
        if path.is_dir() {
            if path.join("kernel").is_file() && path.join("img").is_dir() {
                return Ok(Source::Runtime(path.to_path_buf()));
            }
            if has_images(path) {
                return Ok(Source::Images(path.to_path_buf()));
            }
            let why = "the folder is neither a runtime image folder (kernel, img/) nor a folder of Cuttlefish \
                       images (boot.img, vendor_boot.img, super.img)";
            return Err(NoBuild::Other(why.into()));
        }
        if path.is_file() {
            let archive = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?)
                .map_err(|e| NoBuild::Alone(format!("not a zip archive ({e}); {ALONE}")))?;
            if ["boot.img", "vendor_boot.img", "super.img"]
                .iter()
                .all(|n| archive.index_for_name(n).is_some())
            {
                return Ok(Source::Archive(path.to_path_buf()));
            }
            return Err(NoBuild::Alone(format!(
                "the archive has no boot.img, vendor_boot.img and super.img at its top; {ALONE}"
            )));
        }
        Err(format!("{} does not exist", path.display()).into())
    }

    fn image_dir(&self) -> Option<PathBuf> {
        match self {
            Source::Runtime(dir) => Some(dir.join("img")),
            Source::Images(dir) => Some(dir.clone()),
            Source::Archive(_) => None,
        }
    }

    /// Its images: name without `.img` → size in bytes.
    pub fn images(&self) -> Result<BTreeMap<String, u64>, String> {
        let mut found = BTreeMap::new();
        if let Some(dir) = self.image_dir() {
            for entry in fs::read_dir(&dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .flatten()
            {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let (Some(stem), Ok(meta)) = (name.strip_suffix(".img"), entry.metadata()) {
                    found.insert(stem.to_string(), meta.len());
                }
            }
        } else if let Source::Archive(path) = self {
            let mut archive = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            for index in 0..archive.len() {
                let entry = archive.by_index(index).map_err(|e| e.to_string())?;
                let name = entry.name().map_err(|e| e.to_string())?;
                if let Some(stem) = name.strip_suffix(".img").filter(|s| !s.contains('/')) {
                    found.insert(stem.to_string(), entry.size());
                }
            }
        }
        Ok(found)
    }

    /// Copies the image `name` to `target`, reporting copied bytes.
    pub fn copy_image(
        &self,
        name: &str,
        target: &Path,
        copied: &mut dyn FnMut(u64),
    ) -> Result<(), String> {
        let mut out = File::create(target).map_err(|e| format!("{}: {e}", target.display()))?;
        match (self, self.image_dir()) {
            (_, Some(dir)) => {
                let mut input =
                    File::open(dir.join(format!("{name}.img"))).map_err(|e| e.to_string())?;
                copy(&mut input, &mut out, copied)
            }
            (Source::Archive(path), None) => {
                let mut archive =
                    zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                let mut entry = archive
                    .by_name(&format!("{name}.img"))
                    .map_err(|e| e.to_string())?;
                copy(&mut entry, &mut out, copied)
            }
            _ => Err("no images".into()),
        }
    }
}

fn copy(input: &mut dyn Read, out: &mut File, copied: &mut dyn FnMut(u64)) -> Result<(), String> {
    let mut buffer = vec![0u8; 4 << 20];
    loop {
        let n = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            return out.sync_all().map_err(|e| e.to_string());
        }
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        copied(n as u64);
    }
}
