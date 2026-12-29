// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `snapshot.*` and `vm.suspend`: saved states of a device (`docs/snapshot.md`, ADR 0040).

use std::path::Path;

use luz_snapshot::{Saved, SnapshotError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params naming one snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotName {
    #[schemars(regex(pattern = r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$"))]
    pub name: String,
}

/// One saved snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotInfo {
    pub name: String,
    pub size_bytes: u64,
    /// RFC 3339 time of saving.
    pub created_at: String,
    /// Snapshot format version (`docs/snapshot.md`).
    pub format_version: u32,
    /// Whether the running Android is in it; a snapshot of the disk alone starts with a boot.
    #[serde(default)]
    pub memory: bool,
    /// Why nothing can start from it (damaged, another format), for people; it can still be deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

impl SnapshotInfo {
    /// The snapshot `name` as it lies in `folder`.
    pub fn of(name: &str, folder: &Path, found: &Result<Saved, SnapshotError>) -> SnapshotInfo {
        let manifest = found.as_ref().ok().map(|saved| &saved.manifest);
        SnapshotInfo {
            name: name.into(),
            size_bytes: luz_snapshot::taken_bytes(folder),
            created_at: manifest.map_or_else(String::new, |m| m.created_at.clone()),
            format_version: manifest.map_or(0, |m| m.format_version),
            memory: manifest.is_some_and(|m| m.memory.is_some()),
            problem: found.as_ref().err().map(ToString::to_string),
        }
    }
}

impl From<&Saved> for SnapshotInfo {
    fn from(saved: &Saved) -> SnapshotInfo {
        let name = saved.manifest.name.as_deref().unwrap_or_default();
        SnapshotInfo::of(name, &saved.folder, &Ok(saved.clone()))
    }
}

impl SnapshotList {
    /// The snapshots of the device in `device_dir`, oldest first.
    pub fn of(device_dir: &Path) -> SnapshotList {
        let found = luz_snapshot::list(device_dir);
        let snapshots = found
            .iter()
            .map(|entry| SnapshotInfo::of(&entry.name, &entry.folder, &entry.saved))
            .collect();
        SnapshotList { snapshots }
    }
}

/// Result of `snapshot.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotList {
    pub snapshots: Vec<SnapshotInfo>,
}

/// Result of `snapshot.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteResult {
    /// False when no snapshot had that name.
    pub deleted: bool,
}
