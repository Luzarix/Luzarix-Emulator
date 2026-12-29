// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! 1.9 `snapshots.*`: saved states of a device under a name (`docs/snapshot.md`, ADR 0040).

pub use luz_control::protocol::types::snapshot::{SnapshotInfo, SnapshotList};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::DeviceSelector;

/// Params of `snapshots.save`, `snapshots.load` and `snapshots.delete`: `force` is needed when another client created
/// the device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotParams {
    pub device: DeviceSelector,
    #[schemars(regex(pattern = r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$"))]
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
}
