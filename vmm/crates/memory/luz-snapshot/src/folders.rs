// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where saved states lie in a device's folder: `snapshots/<name>/` and `suspended/`. A state is written in a folder
//! whose name begins with a dot and renamed when it is whole; what a crash left of one is removed by the next.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use crate::DISK;
use crate::error::SnapshotError;
use crate::machine::LayerFile;
use crate::manifest::{Disk, Manifest};
use crate::work::settle_file;

const SNAPSHOTS: &str = "snapshots";
pub(crate) const SUSPENDED: &str = "suspended";
const LONGEST_NAME: usize = 64;
/// How long a change waits for files that a process which just ended, or a virus scanner, still holds.
const HELD_WAIT: Duration = Duration::from_secs(10);
/// Windows' `ERROR_ACCESS_DENIED` (a folder with an open file is renamed) and `ERROR_SHARING_VIOLATION`.
const HELD: [i32; 2] = [5, 32];

/// Which saved state of a device.
#[derive(Debug, Clone, Copy)]
pub enum Place<'a> {
    /// What `vm.suspend` leaves for the next start.
    Suspended,
    Snapshot(&'a str),
}

/// A saved state that is whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub folder: PathBuf,
    pub manifest: Manifest,
}

impl Saved {
    /// Reads the state of `folder` and checks that nothing of it is missing or cut off.
    pub fn read(folder: &Path) -> Result<Saved, SnapshotError> {
        let manifest = Manifest::read(folder)?;
        let mut parts: Vec<(&str, u64)> = Vec::new();
        if manifest.disk.modified_ms.is_none() {
            parts.push((DISK, manifest.disk.bytes));
        }
        let files = manifest.memory.iter().flat_map(|memory| &memory.files);
        parts.extend(files.map(|file| (file.path.as_str(), file.bytes)));
        for (path, bytes) in parts {
            let found = fs::metadata(folder.join(path)).map(|meta| meta.len()).ok();
            if found != Some(bytes) {
                return Err(SnapshotError::Damaged(format!(
                    "the snapshot is damaged: `{path}` is missing or cut off"
                )));
            }
        }
        Ok(Saved {
            folder: folder.to_path_buf(),
            manifest,
        })
    }

    /// Fails when the disk in `device_dir` was written after the state was saved with it.
    pub fn check_disk(&self, device_dir: &Path) -> Result<(), SnapshotError> {
        let now = disk_in_place(&device_dir.join(DISK))?;
        if self.manifest.disk == now {
            return Ok(());
        }
        Err(SnapshotError::Incompatible(
            "the device's disk changed since the state was saved".into(),
        ))
    }
}

/// `path` as the disk of a state that leaves it where it is.
fn disk_in_place(path: &Path) -> io::Result<Disk> {
    let meta = fs::metadata(path)?;
    Ok(Disk {
        bytes: meta.len(),
        modified_ms: Some(modified_ms(&meta)),
    })
}

fn modified_ms(meta: &fs::Metadata) -> u64 {
    let since = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |since| {
        u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
    })
}

/// A file outside the device's folder as a saved state remembers it.
pub fn layer_file(path: &Path) -> io::Result<LayerFile> {
    let meta = fs::metadata(path)?;
    Ok(LayerFile {
        path: path.display().to_string(),
        bytes: meta.len(),
        modified_ms: modified_ms(&meta),
    })
}

/// The disk of a device whose virtual machine just ended, once its processes let go of it and it is written for good.
pub fn settled_disk(device_dir: &Path) -> io::Result<Disk> {
    let path = device_dir.join(DISK);
    patiently(|| settle_file(&path))?;
    disk_in_place(&path)
}

/// The names Windows and macOS take as they are; a dot first is work under way.
fn check_name(name: &str) -> Result<(), SnapshotError> {
    let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let fits = name.len() <= LONGEST_NAME
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(known)
        && !name.ends_with('.');
    if fits {
        Ok(())
    } else {
        Err(SnapshotError::Name(name.into()))
    }
}

pub(crate) fn folder_of(device_dir: &Path, place: Place) -> Result<PathBuf, SnapshotError> {
    match place {
        Place::Suspended => Ok(device_dir.join(SUSPENDED)),
        Place::Snapshot(name) => {
            check_name(name)?;
            Ok(device_dir.join(SNAPSHOTS).join(name))
        }
    }
}

/// A snapshot in the list of a device.
#[derive(Debug)]
pub struct Found {
    pub name: String,
    pub folder: PathBuf,
    /// The reason when it cannot be used: it still takes room and can be deleted.
    pub saved: Result<Saved, SnapshotError>,
}

/// The snapshots of a device, oldest first.
pub fn list(device_dir: &Path) -> Vec<Found> {
    let entries = fs::read_dir(device_dir.join(SNAPSHOTS))
        .into_iter()
        .flatten()
        .flatten();
    let mut found: Vec<Found> = entries
        .filter(|entry| entry.path().is_dir())
        .map(|entry| Found {
            name: entry.file_name().to_string_lossy().into_owned(),
            folder: entry.path(),
            saved: Saved::read(&entry.path()),
        })
        .filter(|entry| !entry.name.starts_with('.'))
        .collect();
    found.sort_by_key(|entry| {
        let saved = entry.saved.as_ref().ok();
        let at = saved.map(|saved| saved.manifest.created_at.clone());
        (at, entry.name.clone())
    });
    found
}

/// The snapshot `name`, whole.
pub fn find(device_dir: &Path, name: &str) -> Result<Saved, SnapshotError> {
    let folder = folder_of(device_dir, Place::Snapshot(name))?;
    if !folder.is_dir() {
        return Err(SnapshotError::NotFound(name.into()));
    }
    Saved::read(&folder)
}

/// Bytes the files under `folder` take on their volume.
pub fn taken_bytes(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => taken_bytes(&entry.path()),
            _ => luz_platform::room::taken_bytes(&entry.path()).unwrap_or(0),
        })
        .sum()
}

/// Deletes the snapshot `name`; `false`: there was none.
pub fn delete(device_dir: &Path, name: &str) -> Result<bool, SnapshotError> {
    let folder = folder_of(device_dir, Place::Snapshot(name))?;
    if !folder.is_dir() {
        return Ok(false);
    }
    // Out of the list at once, whatever still holds its files.
    let gone = folder.with_file_name(format!(".{name}"));
    remove(&gone)?;
    patiently(|| fs::rename(&folder, &gone))?;
    remove(&gone)?;
    Ok(true)
}

/// Removes a folder with all it holds; fine without one.
pub(crate) fn remove(folder: &Path) -> io::Result<()> {
    patiently(|| match fs::remove_dir_all(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    })
}

/// Repeats `action` while something still holds the files, for up to `HELD_WAIT`.
pub fn patiently(mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let deadline = Instant::now() + HELD_WAIT;
    loop {
        match action() {
            Err(error)
                if cfg!(windows)
                    && error
                        .raw_os_error()
                        .is_some_and(|code| HELD.contains(&code))
                    && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

#[cfg(test)]
#[path = "folders_tests.rs"]
mod tests;
