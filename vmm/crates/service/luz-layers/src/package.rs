// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A user's package → a tree with `product/` and `system_ext/` (ADR 0012, "Sources"): a LiteGapps archive
//! (`files/files.tar.xz` holding `<arch>/<api level>/system/…`), a flashable archive, or a folder. Files meant for
//! `system` itself go to `product`, where privileged apps and their allowlists work the same.

use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};

/// What the package says about its target; absent when it does not say.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Target {
    pub arch: Option<String>,
    pub api_level: Option<u32>,
}

const LITEGAPPS_FILES: &str = "files/files.tar.xz";

/// Where a package path lands in the tree: `[system/]product|system_ext|<other>/rest` → `product|system_ext/rest`.
fn destination(parts: &[String]) -> Option<PathBuf> {
    let parts = match parts.first().map(String::as_str) {
        Some("system") => &parts[1..],
        _ => parts,
    };
    let (first, rest) = parts.split_first()?;
    let mut path = match first.as_str() {
        "product" | "system_ext" => PathBuf::from(first),
        _ => PathBuf::from("product").join(first),
    };
    rest.iter().for_each(|part| path.push(part));
    Some(path)
}

/// Normal path components only (no `..`, no roots).
fn components(path: &Path) -> Option<Vec<String>> {
    path.components()
        .map(|c| match c {
            Component::Normal(part) => part.to_str().map(str::to_string),
            Component::CurDir => Some(String::new()),
            _ => None,
        })
        .filter(|part| part.as_ref().is_none_or(|p| !p.is_empty()))
        .collect()
}

/// Calls `progress` with the share of `total` read so far.
struct Counted<'a, R> {
    inner: R,
    read: u64,
    total: u64,
    progress: &'a mut dyn FnMut(u8),
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        let before = self.read * 100 / self.total.max(1);
        self.read += n as u64;
        let now = self.read * 100 / self.total.max(1);
        if now != before {
            (self.progress)(now.min(100) as u8);
        }
        Ok(n)
    }
}

fn write_file(tree: &Path, relative: &Path, reader: &mut dyn Read) -> Result<(), String> {
    let target = tree.join(relative);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut out = File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    io::copy(reader, &mut out).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(())
}

/// LiteGapps: the inner tar, decompressed to `work`, then unpacked (`<arch>/<api>/system/<part>/…`).
fn litegapps(
    archive: &mut zip::ZipArchive<File>,
    tree: &Path,
    work: &Path,
    progress: &mut dyn FnMut(u8),
) -> Result<Target, String> {
    let inner = archive
        .by_name(LITEGAPPS_FILES)
        .map_err(|e| e.to_string())?;
    let total = inner.size();
    let tar_path = work.join("files.tar");
    let mut tar_file = File::create(&tar_path).map_err(|e| e.to_string())?;
    let counted = Counted {
        inner,
        read: 0,
        total,
        progress,
    };
    lzma_rs::xz_decompress(&mut BufReader::new(counted), &mut tar_file)
        .map_err(|e| format!("{LITEGAPPS_FILES}: {e:?}"))?;
    drop(tar_file);
    let mut target = Target::default();
    let mut tar = tar::Archive::new(File::open(&tar_path).map_err(|e| e.to_string())?);
    for entry in tar.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let parts =
            components(&path).ok_or_else(|| format!("{}: not a plain path", path.display()))?;
        if parts.len() < 4 || parts[2] != "system" || !entry.header().entry_type().is_file() {
            continue;
        }
        target.arch.get_or_insert_with(|| parts[0].clone());
        target.api_level = target.api_level.or_else(|| parts[1].parse().ok());
        if target.arch.as_deref() != Some(parts[0].as_str()) {
            return Err("the package holds more than one architecture".into());
        }
        let relative = destination(&parts[2..]).ok_or("empty path")?;
        write_file(tree, &relative, &mut entry)?;
    }
    fs::remove_file(&tar_path).map_err(|e| e.to_string())?;
    Ok(target)
}

/// A flashable archive: its `[system/]product`, `[system/]system_ext` and `system/<other>` entries.
fn flashable(
    archive: &mut zip::ZipArchive<File>,
    tree: &Path,
    progress: &mut dyn FnMut(u8),
) -> Result<Target, String> {
    let count = archive.len();
    for index in 0..count {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let Some(parts) = components(&path) else {
            continue;
        };
        let wanted = matches!(
            parts.first().map(String::as_str),
            Some("system" | "product" | "system_ext")
        );
        if wanted && entry.is_file() && parts.len() > 1 {
            write_file(tree, &destination(&parts).ok_or("empty path")?, &mut entry)?;
        }
        progress(((index + 1) * 100 / count.max(1)) as u8);
    }
    Ok(Target::default())
}

fn copy_folder(source: &Path, tree: &Path, prefix: &[String]) -> Result<(), String> {
    for entry in fs::read_dir(source)
        .map_err(|e| format!("{}: {e}", source.display()))?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let mut parts = prefix.to_vec();
        parts.push(name);
        let path = entry.path();
        if path.is_dir() {
            copy_folder(&path, tree, &parts)?;
        } else if path.is_file() && parts.len() > 1 {
            let relative = destination(&parts).ok_or("empty path")?;
            write_file(
                tree,
                &relative,
                &mut File::open(&path).map_err(|e| e.to_string())?,
            )?;
        }
    }
    Ok(())
}

/// Unpacks the package at `source` into `tree`; `work` holds temporary files.
pub fn stage(
    source: &Path,
    tree: &Path,
    work: &Path,
    progress: &mut dyn FnMut(u8),
) -> Result<Target, String> {
    if source.is_dir() {
        for top in ["system", "product", "system_ext"] {
            if source.join(top).is_dir() {
                copy_folder(&source.join(top), tree, &[top.to_string()])?;
            }
        }
        return Ok(Target::default());
    }
    let file = File::open(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("{}: not a zip archive ({e})", source.display()))?;
    if archive.index_for_name(LITEGAPPS_FILES).is_some() {
        litegapps(&mut archive, tree, work, progress)
    } else {
        flashable(&mut archive, tree, progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(path: &str) -> Vec<String> {
        path.split('/').map(str::to_string).collect()
    }

    #[test]
    fn package_paths_map_to_layer_partitions() {
        let at = |p: &str| destination(&parts(p)).map(|d| d.to_string_lossy().replace('\\', "/"));
        assert_eq!(
            at("system/product/priv-app/A/A.apk").as_deref(),
            Some("product/priv-app/A/A.apk")
        );
        assert_eq!(
            at("system/system_ext/etc/x.xml").as_deref(),
            Some("system_ext/etc/x.xml")
        );
        assert_eq!(
            at("system/priv-app/B/B.apk").as_deref(),
            Some("product/priv-app/B/B.apk")
        );
        assert_eq!(
            at("product/app/C/C.apk").as_deref(),
            Some("product/app/C/C.apk")
        );
    }

    #[test]
    fn only_plain_paths_pass() {
        assert_eq!(
            components(Path::new("a/./b")),
            Some(vec!["a".into(), "b".into()])
        );
        assert_eq!(components(Path::new("a/../b")), None);
    }
}
