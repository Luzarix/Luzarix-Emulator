// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The paths of a recipe (ADR 0033): what it reads stays inside its folder, links included, and what it writes stays
//! inside the parts of `product` and `system_ext` that are the user's.

use std::fs;
use std::path::{Path, PathBuf};

use crate::PARTITIONS;

const PATH_MAX: usize = 1024;
const DEPTH_MAX: usize = 32;
const NAME_MAX: usize = 128;

/// Folders and files of a partition that belong to the image, with the reason for people.
const KEPT: [(&str, &str); 10] = [
    ("app", "apps go into `apps`"),
    ("priv-app", "apps go into `apps`"),
    ("apex", "Android's modules belong to the image"),
    ("etc/selinux", "the security policy belongs to the image"),
    (
        "etc/security",
        "the certificates of the system belong to the image",
    ),
    ("etc/vintf", "the hardware description belongs to the board"),
    (
        "etc/init",
        "`init` reads these files before a layer is there; use `scripts`",
    ),
    ("etc/luzarix", "it belongs to the board"),
    ("etc/build.prop", "properties go into `properties`"),
    ("build.prop", "properties go into `properties`"),
];

/// A name Windows would read as something else: a device, a stream, or the name without its last dot.
fn odd_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_lowercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            rest.chars().count() == 1 && rest.starts_with(|c| "123456789¹²³".contains(c))
        })
    };
    ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem.as_str())
        || numbered("com")
        || numbered("lpt")
        || name.ends_with(['.', ' '])
}

/// The parts of a relative path with `/`; refuses roots, drives, `..` and names that are no file names.
fn parts(path: &str) -> Result<Vec<&str>, String> {
    if path.is_empty() || path.len() > PATH_MAX {
        return Err(format!("a path has 1 to {PATH_MAX} characters"));
    }
    if path.contains('\\') {
        return Err("write the path with `/`".into());
    }
    if path.starts_with('/') || path.contains(':') {
        return Err(
            "a path inside the recipe's folder is expected, without a drive or a leading `/`"
                .into(),
        );
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() > DEPTH_MAX {
        return Err(format!("more than {DEPTH_MAX} folders deep"));
    }
    for part in &parts {
        if part.is_empty() || *part == "." || *part == ".." {
            return Err("the path has empty parts, `.` or `..`".into());
        }
        if odd_name(part) || part.contains(|c: char| c.is_control() || "<>\"|?*".contains(c)) {
            return Err(format!("`{part}` cannot be a file name"));
        }
    }
    Ok(parts)
}

/// The existing file or folder `path` of the recipe in `root`; a link anywhere on the way is refused.
pub fn source(root: &Path, path: &str) -> Result<PathBuf, String> {
    let mut found = root.to_path_buf();
    for part in parts(path)? {
        found.push(part);
        let meta = fs::symlink_metadata(&found)
            .map_err(|_| "no such file in the recipe's folder".to_string())?;
        // Junctions of Windows count as links here.
        if meta.file_type().is_symlink() {
            return Err(format!("`{part}` is a link; links are not followed"));
        }
    }
    inside(root, &found)?;
    Ok(found)
}

/// Whether the file that `path` really is lies in `root`; asked again when it is read.
pub fn inside(root: &Path, path: &Path) -> Result<(), String> {
    let real = |path: &Path| fs::canonicalize(path).map_err(|e| e.to_string());
    if real(path)?.starts_with(real(root)?) {
        Ok(())
    } else {
        Err("the file is outside the recipe's folder".into())
    }
}

/// `/product/media/x` → `product/media/x`, when a recipe may put a file there.
pub fn target(path: &str) -> Result<String, String> {
    let inner = path
        .strip_prefix('/')
        .ok_or("the path starts with /product/ or /system_ext/")?;
    let parts = parts(inner)?;
    if !PARTITIONS.contains(&parts[0]) || parts.len() < 2 {
        return Err("only paths under /product/ and /system_ext/ can be written".into());
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "._+-@=,".contains(c);
    if let Some(part) = parts
        .iter()
        .find(|part| part.len() > NAME_MAX || !part.chars().all(plain))
    {
        return Err(format!(
            "`{part}`: names in the device have Latin letters, digits and ._+-@=, only"
        ));
    }
    // Two names that differ only in capitals are one file while the layer is made on Windows.
    let lower = parts[1..].join("/").to_ascii_lowercase();
    if let Some((_, why)) = KEPT
        .iter()
        .find(|(kept, _)| lower == *kept || lower.starts_with(&format!("{kept}/")))
    {
        return Err(format!("a recipe cannot write there: {why}"));
    }
    if parts[1..].iter().any(|part| own(part)) {
        return Err(
            "a recipe cannot write there: names that begin with `luzarix` are the board's".into(),
        );
    }
    Ok(inner.to_string())
}

/// Whether `path` of [`target`] is a file in a folder of its partition, not one of the partition's own folders.
pub fn is_deep(path: &str) -> bool {
    path.split('/').count() > 2
}

/// Whether a file or folder name is one of the board's own.
pub fn own(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("luzarix")
}

/// `/product/app/Calendar` → `product/app/Calendar`: the folder of an app.
pub fn app_folder(path: &str) -> Result<String, String> {
    let wanted = "the folder of an app is expected: /product/app/<Name>, /product/priv-app/<Name> or the same under \
                  /system_ext; apps of other partitions cannot be left out";
    let inner = path.strip_prefix('/').ok_or(wanted)?;
    let parts = parts(inner)?;
    let kind = parts
        .get(1)
        .is_some_and(|kind| ["app", "priv-app"].contains(kind));
    if parts.len() != 3 || !PARTITIONS.contains(&parts[0]) || !kind {
        return Err(wanted.into());
    }
    Ok(inner.to_string())
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
