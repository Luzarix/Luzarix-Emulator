// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What `device <d> install` and `put` send, one job per call. The APKs of one app are one installation, by the rule of
//! the Manager's drop (`drop-plan.ts`): a `split_*.apk` belongs to the `base.apk` of its own folder, and without one
//! it is an app of its own.

use std::path::{Path, PathBuf};

/// Archives of an app's APKs, which are not read yet.
const ARCHIVES: [&str; 3] = [".apks", ".xapk", ".apkm"];
pub const ARCHIVE_REFUSAL: &str = ".apks, .xapk and .apkm archives are not supported yet.";

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// The file the job is named after.
    pub name: String,
    pub files: Vec<PathBuf>,
}

impl Job {
    fn of(files: Vec<PathBuf>) -> Job {
        let name = files
            .first()
            .map(|file| base_name(file))
            .unwrap_or_default();
        Job { name, files }
    }
}

/// The installations of `files` (absolute paths), in the order they came; `Err` is the kind and message of a refusal.
pub fn installs(files: &[PathBuf]) -> Result<Vec<Job>, (&'static str, String)> {
    for file in files {
        let name = base_name(file).to_lowercase();
        if ARCHIVES.iter().any(|end| name.ends_with(end)) {
            return Err(("not_supported", ARCHIVE_REFUSAL.into()));
        }
        if !name.ends_with(".apk") {
            let shown = file.display();
            let message = format!("`{shown}` is not an APK (`device <device> put` copies a file)");
            return Err(("invalid_params", message));
        }
    }
    let bases: Vec<String> = files
        .iter()
        .filter(|f| is_base(f))
        .map(|f| folder_of(f))
        .collect();
    let grouped = |file: &PathBuf| is_split(file) && bases.contains(&folder_of(file));
    let jobs = files.iter().filter(|file| !grouped(file)).map(|file| {
        let mut all = vec![file.clone()];
        if is_base(file) {
            let folder = folder_of(file);
            let own = |other: &&PathBuf| grouped(other) && folder_of(other) == folder;
            all.extend(files.iter().filter(own).cloned());
        }
        Job::of(all)
    });
    Ok(jobs.collect())
}

/// One copy into Download per file.
pub fn copies(files: &[PathBuf]) -> Vec<Job> {
    files
        .iter()
        .map(|file| Job::of(vec![file.clone()]))
        .collect()
}

fn base_name(file: &Path) -> String {
    file.file_name().map_or_else(
        || file.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn folder_of(file: &Path) -> String {
    file.parent()
        .map(|folder| folder.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn is_base(file: &Path) -> bool {
    base_name(file).eq_ignore_ascii_case("base.apk")
}

fn is_split(file: &Path) -> bool {
    let name = base_name(file).to_lowercase();
    name.len() > "split_.apk".len() && name.starts_with("split_") && name.ends_with(".apk")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn the_splits_of_one_app_are_one_installation() {
        let files = paths(&[
            "a/split_config.de.apk",
            "a/base.apk",
            "b/split_alone.apk",
            "a/split_config.x86.apk",
            "c/Other.APK",
        ]);
        let jobs = installs(&files).unwrap();
        let shown: Vec<(&str, usize)> = jobs.iter().map(|j| (&*j.name, j.files.len())).collect();
        assert_eq!(
            shown,
            [("base.apk", 3), ("split_alone.apk", 1), ("Other.APK", 1)]
        );
    }

    #[test]
    fn only_apks_are_installed() {
        let refused = |name: &str| installs(&paths(&["a.apk", name])).unwrap_err().0;
        assert_eq!(refused("game.xapk"), "not_supported");
        assert_eq!(refused("photo.png"), "invalid_params");
        assert_eq!(copies(&paths(&["a.apk", "photo.png"])).len(), 2);
    }
}
