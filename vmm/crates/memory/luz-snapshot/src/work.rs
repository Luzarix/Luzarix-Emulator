// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Writing a saved state: in a folder of its own beside the place it goes to, renamed once it is whole.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::error::SnapshotError;
use crate::folders::{Place, Saved, folder_of, patiently, remove};
use crate::manifest::{KeptFile, MANIFEST, Manifest};

/// A state being written; dropped unfinished, it is removed.
#[derive(Debug)]
pub struct Work {
    folder: PathBuf,
    target: PathBuf,
}

impl Work {
    /// An empty folder for the state of `place`; an earlier state stays until the one to come is whole.
    pub fn begin(device_dir: &Path, place: Place) -> Result<Work, SnapshotError> {
        let target = folder_of(device_dir, place)?;
        let name = target
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let folder = target.with_file_name(format!(".{}", name.unwrap_or_default()));
        remove(&folder)?;
        fs::create_dir_all(&folder)?;
        Ok(Work { folder, target })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The file or every file of the folder `part`, on the disk for good: a manifest must not outlive what it lists.
    pub fn settle(&self, part: &str) -> io::Result<Vec<KeptFile>> {
        let mut found = Vec::new();
        self.settle_into(part, &mut found)?;
        found.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(found)
    }

    fn settle_into(&self, part: &str, found: &mut Vec<KeptFile>) -> io::Result<()> {
        let path = self.folder.join(part);
        if path.is_dir() {
            for entry in fs::read_dir(&path)? {
                let name = entry?.file_name();
                self.settle_into(&format!("{part}/{}", name.to_string_lossy()), found)?;
            }
            return Ok(());
        }
        settle_file(&path)?;
        found.push(KeptFile {
            path: part.into(),
            bytes: fs::metadata(&path)?.len(),
        });
        Ok(())
    }

    /// Writes the manifest and puts the state in its place, over an earlier one.
    pub fn finish(self, manifest: Manifest) -> Result<Saved, SnapshotError> {
        let text = serde_json::to_string_pretty(&manifest).map_err(io::Error::other)?;
        let mut file = File::create(self.folder.join(MANIFEST))?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        remove(&self.target)?;
        patiently(|| fs::rename(&self.folder, &self.target))?;
        Ok(Saved {
            folder: self.target.clone(),
            manifest,
        })
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        // Renamed away once finished.
        let _ = remove(&self.folder);
    }
}

/// Puts what was written to `path` on the disk for good.
pub(crate) fn settle_file(path: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).open(path)?.sync_all()
}
