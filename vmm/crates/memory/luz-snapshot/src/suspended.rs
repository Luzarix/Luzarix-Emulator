// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The state `vm.suspend` leaves for the next start. It is used once: the disk moves on with Android.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::SnapshotError;
use crate::folders::{SUSPENDED, Saved, patiently, remove};

/// The state a start took: the disk has moved on since, nothing may start from it again.
const RESUMING: &str = ".resuming";
/// Why the last start could not go on from its state, for the start after it.
const REFUSED: &str = "resume-refused.txt";

/// The folder of the state the device was suspended with, when it has one.
pub fn suspended(device_dir: &Path) -> Option<PathBuf> {
    let folder = device_dir.join(SUSPENDED);
    folder.is_dir().then_some(folder)
}

/// Takes the state the device was suspended with, for this start alone: no later one finds it, since the disk moves
/// on with this one. `None`: the device was not suspended.
pub fn take_suspended(device_dir: &Path) -> Option<Result<Saved, SnapshotError>> {
    let folder = suspended(device_dir)?;
    let taken = device_dir.join(RESUMING);
    let moved = remove(&taken).and_then(|()| patiently(|| fs::rename(&folder, &taken)));
    Some(moved.map_err(SnapshotError::from).and_then(|()| {
        Saved::read(&taken).and_then(|saved| saved.check_disk(device_dir).map(|()| saved))
    }))
}

/// Removes the state the last start took: it is in use no more.
pub fn resuming_done(device_dir: &Path) -> io::Result<()> {
    remove(&device_dir.join(RESUMING))
}

/// The state the last start took could not be loaded because of `why`: the next start, a boot, says so.
pub fn resuming_failed(device_dir: &Path, why: &str) -> io::Result<()> {
    resuming_done(device_dir)?;
    fs::write(device_dir.join(REFUSED), why)
}

/// Whether the last start could not load its state and no start has told that yet.
pub fn has_refusal(device_dir: &Path) -> bool {
    device_dir.join(REFUSED).is_file()
}

/// What `resuming_failed` left for this start.
pub fn take_refusal(device_dir: &Path) -> Option<String> {
    let path = device_dir.join(REFUSED);
    let why = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    Some(why)
}

/// Drops the state the device was suspended with; fine without one.
pub fn drop_suspended(device_dir: &Path) -> io::Result<()> {
    remove(&device_dir.join(SUSPENDED))
}
