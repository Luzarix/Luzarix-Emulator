// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Snapshots of a device that is off: its disk, and the running Android with it when the device was suspended. Loading
//! one puts the disk back, and the next start goes on from the state or boots.

use std::fs;
use std::io;
use std::path::Path;

use luz_control::protocol::types::snapshot::SnapshotInfo;
use luz_platform::room;
use luz_snapshot::{
    DISK, Disk, FORMAT_VERSION, Manifest, Memory, Place, Saved, SnapshotError, Work,
};

use super::check_room;
use crate::assemble::IDENTITY_RESET;
use crate::disk::sparse_copy;
use crate::log::utc_now;

/// Saves the device of `device_dir`, which is off, under `name`.
pub fn save(device_dir: &Path, name: &str) -> Result<SnapshotInfo, SnapshotError> {
    let source = device_dir.join(DISK);
    // The disk of a copy still has the identity of the device it was copied from (`clone.rs`).
    if !source.is_file() || device_dir.join(IDENTITY_RESET).exists() {
        let why = "the device has never been started: there is nothing of its own to save yet";
        return Err(io::Error::new(io::ErrorKind::NotFound, why).into());
    }
    let work = Work::begin(device_dir, Place::Snapshot(name))?;
    // A state that no longer fits its disk is as good as none.
    let suspended = luz_snapshot::suspended(device_dir)
        .and_then(|folder| Saved::read(&folder).ok())
        .filter(|saved| saved.check_disk(device_dir).is_ok());
    check_room(device_dir, room::taken_bytes(&source)?)?;
    sparse_copy(&source, &work.folder().join(DISK))?;
    let bytes = work.settle(DISK)?.iter().map(|file| file.bytes).sum();
    let (created_at, memory) = match suspended {
        None => (utc_now(), None),
        Some(saved) => {
            take_over(&saved, work.folder())?;
            (saved.manifest.created_at, saved.manifest.memory)
        }
    };
    let disk = Disk {
        bytes,
        modified_ms: None,
    };
    let saved = work.finish(manifest(Some(name), created_at, disk, memory))?;
    Ok(SnapshotInfo::from(&saved))
}

/// Puts the snapshot `name` back into the device of `device_dir`, which is off. What the device had is gone.
pub fn load(device_dir: &Path, name: &str) -> Result<SnapshotInfo, SnapshotError> {
    let saved = luz_snapshot::find(device_dir, name)?;
    let source = saved.folder.join(DISK);
    check_room(device_dir, room::taken_bytes(&source)?)?;
    let part = device_dir.join("os_disk.img.part");
    sparse_copy(&source, &part).inspect_err(|_| drop(fs::remove_file(&part)))?;
    // In this order a crash in between leaves a disk without a state, never one with a foreign state.
    luz_snapshot::drop_suspended(device_dir)?;
    // A device that just ended may still hold its disk for a moment.
    luz_snapshot::patiently(|| fs::rename(&part, device_dir.join(DISK)))?;
    let disk = luz_snapshot::settled_disk(device_dir)?;
    if let Some(memory) = saved.manifest.memory.clone() {
        let work = Work::begin(device_dir, Place::Suspended)?;
        take_over(&saved, work.folder())?;
        let created_at = saved.manifest.created_at.clone();
        work.finish(manifest(None, created_at, disk, Some(memory)))?;
    }
    Ok(SnapshotInfo::from(&saved))
}

/// The files of the running Android of `saved` in `folder` too. They are only read from now on, so both may be the
/// same files; a volume without hard links gets copies.
fn take_over(saved: &Saved, folder: &Path) -> io::Result<()> {
    let files = saved
        .manifest
        .memory
        .iter()
        .flat_map(|memory| &memory.files);
    for file in files {
        let (from, to) = (saved.folder.join(&file.path), folder.join(&file.path));
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::hard_link(&from, &to).or_else(|_| fs::copy(&from, &to).map(|_| ()))?;
    }
    Ok(())
}

fn manifest(
    name: Option<&str>,
    created_at: String,
    disk: Disk,
    memory: Option<Memory>,
) -> Manifest {
    Manifest {
        format_version: FORMAT_VERSION,
        name: name.map(String::from),
        created_at,
        luzvm: env!("CARGO_PKG_VERSION").into(),
        disk,
        memory,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_of_a_device_that_is_off_is_saved_and_put_back() {
        let device = std::env::temp_dir().join(format!("luz-at-rest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&device);
        fs::create_dir_all(&device).unwrap();
        assert!(save(&device, "early").is_err(), "no disk yet");
        let disk = device.join(DISK);
        fs::write(&disk, b"as it was").unwrap();
        fs::write(device.join(IDENTITY_RESET), "").unwrap();
        assert!(save(&device, "early").is_err(), "a copy of another device");
        fs::remove_file(device.join(IDENTITY_RESET)).unwrap();
        let info = save(&device, "clean").unwrap();
        assert_eq!((info.name.as_str(), info.memory), ("clean", false));
        assert!(info.size_bytes > 0 && info.problem.is_none());
        fs::write(&disk, b"changed since").unwrap();
        load(&device, "clean").unwrap();
        assert_eq!(fs::read(&disk).unwrap(), b"as it was");
        assert!(luz_snapshot::suspended(&device).is_none(), "it boots");
        assert!(!device.join("os_disk.img.part").exists());
        assert!(matches!(
            load(&device, "none"),
            Err(SnapshotError::NotFound(_))
        ));
        fs::remove_dir_all(&device).unwrap();
    }
}
