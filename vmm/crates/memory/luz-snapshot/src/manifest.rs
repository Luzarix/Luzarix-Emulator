// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `manifest.json` (`docs/snapshot.schema.json`), written last: a folder without it is no snapshot.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::SnapshotError;
use crate::machine::Machine;

/// The format this version writes and the only one it reads: no program was released with an older one.
pub const FORMAT_VERSION: u32 = 1;
pub(crate) const MANIFEST: &str = "manifest.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format_version: u32,
    /// Absent for the state a suspended device goes on from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// RFC 3339, UTC.
    pub created_at: String,
    /// The version of the runtime that wrote it.
    pub luzvm: String,
    pub disk: Disk,
    /// Absent: the disk alone, of a device that was off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Memory>,
}

/// The disk a state belongs to: memory and disk are of the same moment, any other pair ruins the file system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    pub bytes: u64,
    /// With the disk left in the device's folder: when it was last written, in ms since the Unix epoch. Absent when
    /// the snapshot has a copy of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_ms: Option<u64>,
}

/// The running Android.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub guest_mib: u32,
    pub machine: Machine,
    /// Every file of the state with its size, paths from the snapshot's folder.
    pub files: Vec<KeptFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptFile {
    pub path: String,
    pub bytes: u64,
}

impl Manifest {
    /// Reads the manifest of `folder`; the format number comes first, so another format says so instead of
    /// failing on its members.
    pub(crate) fn read(folder: &Path) -> Result<Manifest, SnapshotError> {
        let text = fs::read_to_string(folder.join(MANIFEST))?;
        let unreadable = |error| {
            SnapshotError::Damaged(format!("the manifest of the snapshot is damaged: {error}"))
        };
        let value: Value = serde_json::from_str(&text).map_err(unreadable)?;
        let format = value["format_version"].as_u64().unwrap_or(0);
        if format != u64::from(FORMAT_VERSION) {
            return Err(SnapshotError::Incompatible(format!(
                "the snapshot has format {format}, this version reads format {FORMAT_VERSION}"
            )));
        }
        serde_json::from_value(value).map_err(unreadable)
    }
}
