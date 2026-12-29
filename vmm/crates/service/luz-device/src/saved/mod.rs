// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Saved states of a device (ADR 0040, `docs/snapshot.md`): the running Android written to files (`keep`), a start
//! that goes on from them (`resume`), and snapshots of a device that is off (`at_rest`).

pub mod at_rest;
mod control;
pub(crate) mod handlers;
mod keep;
mod machine;
pub(crate) mod resume;

use std::io;
use std::path::Path;

use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_platform::room;
use luz_snapshot::SnapshotError;

pub use resume::waits;

/// What stays free on the volume when a state is saved: running devices write to their disks meanwhile.
const LEFT_FREE: u64 = 1 << 30;

/// A service that has to go on with the same Android after a saved state is loaded.
pub trait KeepsState: Send {
    /// Android is about to stand still: ends what must not be cut in two.
    fn stops(&self) {}
    /// Android stands still: writes to `folder` what the service needs to go on; it finds the files again through
    /// `DeviceSpec::resume_from`.
    fn save(&self, folder: &Path) -> io::Result<()>;
    /// Android runs again after it stood still for a snapshot, or was not saved after `stops`.
    fn went_on(&self);
}

/// Whether the run that just ended could not load its state: the device still has to boot.
pub fn load_failed(device_dir: &Path) -> bool {
    luz_snapshot::has_refusal(device_dir)
}

/// The LVMP error of a refused or failed snapshot call.
pub(crate) fn failure(error: SnapshotError) -> ErrorObject {
    let kind = match &error {
        SnapshotError::Name(_) => ErrorKind::InvalidParams,
        SnapshotError::NotFound(_) => ErrorKind::NotFound,
        SnapshotError::Incompatible(_) | SnapshotError::Damaged(_) => ErrorKind::Incompatible,
        SnapshotError::Io(_) => ErrorKind::Resource,
    };
    ErrorObject::new(kind, error.to_string())
}

/// Fails when `bytes` more would fill the volume of `folder`.
fn check_room(folder: &Path, bytes: u64) -> io::Result<()> {
    // A volume that does not tell fails at the writing instead.
    let Ok(free) = room::free_bytes(folder) else {
        return Ok(());
    };
    let needed = bytes + LEFT_FREE;
    if free >= needed {
        return Ok(());
    }
    let gib = |bytes: u64| bytes as f64 / f64::from(1 << 30);
    Err(io::Error::new(
        io::ErrorKind::StorageFull,
        format!(
            "not enough room to save the state: {:.1} GB are free, {:.1} GB may be needed",
            gib(free),
            gib(needed)
        ),
    ))
}
