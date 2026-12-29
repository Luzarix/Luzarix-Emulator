// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Saved states of a fake device: its disk, and a file that stands for its running Android.

use std::fs;
use std::path::Path;

use luz_api::types::snapshots::SnapshotInfo;
use luz_snapshot::{DISK, Disk, FORMAT_VERSION, Manifest, Place, SnapshotError, Work};
use serde_json::{Value, json};

use crate::runtime::SnapshotAction;

const TIME: &str = "2026-12-24T10:00:00Z";

/// Whether the device goes on; its state is used up either way.
pub(super) fn resume(device_dir: &Path, cold: bool) -> bool {
    let found = luz_snapshot::take_suspended(device_dir);
    let _ = luz_snapshot::resuming_done(device_dir);
    !cold && matches!(found, Some(Ok(_)))
}

pub(super) fn act(
    action: SnapshotAction,
    device_dir: &Path,
    name: &str,
) -> Result<SnapshotInfo, SnapshotError> {
    match action {
        SnapshotAction::Save => save(device_dir, Some(name)),
        SnapshotAction::Load => load(device_dir, name),
    }
}

/// The answer of a device that cannot be saved.
pub(super) fn refusal(id: &Value) -> Value {
    let data = json!({ "kind": "resource", "retryable": false });
    let error = json!({ "code": -32007, "message": "not enough room", "data": data });
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}

/// The state under `name`, or the one the next start goes on from.
pub(super) fn save(device_dir: &Path, name: Option<&str>) -> Result<SnapshotInfo, SnapshotError> {
    let place = name.map_or(Place::Suspended, Place::Snapshot);
    let work = Work::begin(device_dir, place)?;
    let mut disk = luz_snapshot::settled_disk(device_dir)?;
    if name.is_some() {
        fs::copy(device_dir.join(DISK), work.folder().join(DISK))?;
        disk.modified_ms = None;
    }
    let saved = work.finish(manifest(name, disk))?;
    Ok(SnapshotInfo::from(&saved))
}

/// The disk of the snapshot; the next start boots.
fn load(device_dir: &Path, name: &str) -> Result<SnapshotInfo, SnapshotError> {
    let saved = luz_snapshot::find(device_dir, name)?;
    luz_snapshot::drop_suspended(device_dir)?;
    fs::copy(saved.folder.join(DISK), device_dir.join(DISK))?;
    Ok(SnapshotInfo::from(&saved))
}

fn manifest(name: Option<&str>, disk: Disk) -> Manifest {
    Manifest {
        format_version: FORMAT_VERSION,
        name: name.map(String::from),
        created_at: TIME.into(),
        luzvm: "fake".into(),
        disk,
        memory: None,
    }
}
