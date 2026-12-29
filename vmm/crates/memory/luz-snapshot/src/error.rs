// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Why a saved state cannot be used.

use std::fmt;
use std::io;

#[derive(Debug)]
pub enum SnapshotError {
    /// Not a name a snapshot can have.
    Name(String),
    /// No snapshot has that name.
    NotFound(String),
    /// Written by another version, for another device configuration or on another computer.
    Incompatible(String),
    /// A part is missing or cut off.
    Damaged(String),
    Io(io::Error),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SnapshotError::Name(name) => write!(
                f,
                "`{name}` cannot name a snapshot: use up to 64 letters, digits, `.`, `_` and `-`, a letter or digit first"
            ),
            SnapshotError::NotFound(name) => write!(f, "no snapshot `{name}`"),
            SnapshotError::Incompatible(why) | SnapshotError::Damaged(why) => f.write_str(why),
            SnapshotError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SnapshotError {}

impl From<io::Error> for SnapshotError {
    fn from(error: io::Error) -> SnapshotError {
        SnapshotError::Io(error)
    }
}
