// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Saved states of a device (`docs/snapshot.md`, ADR 0040): what lies in a snapshot's folder, whether it is whole and
//! whether this computer can go on from it. crosvm writes and reads the machine itself; the runtime (`luz-device`)
//! puts both together.

#![forbid(unsafe_code)]

mod error;
mod folders;
mod machine;
mod manifest;
mod suspended;
mod work;

pub use error::SnapshotError;
pub use folders::{
    Found, Place, Saved, delete, find, layer_file, list, patiently, settled_disk, taken_bytes,
};
pub use machine::{LayerFile, Machine};
pub use manifest::{Disk, FORMAT_VERSION, KeptFile, Manifest, Memory};
pub use suspended::{
    drop_suspended, has_refusal, resuming_done, resuming_failed, suspended, take_refusal,
    take_suspended,
};
pub use work::Work;

/// The disk of a snapshot, named as in a device folder.
pub const DISK: &str = "os_disk.img";
/// crosvm's own folder inside a saved state.
pub const MACHINE: &str = "machine";
/// What the runtime's services need to go on with the same Android.
pub const SERVICES: &str = "services";
