// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `layers.*` (1.1): read-only layers the service builds from a user's package of system apps and puts under
//! devices' partitions (ADR 0012).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::Arch;
use super::recipes::LayerRecipe;

/// A layer by its id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct LayerId(#[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}$"))] pub String);

/// One layer of the user's library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerInfo {
    /// `luz-config` names it in `layers`.
    pub id: LayerId,
    /// The name given to `layers.add`, or the package's own.
    pub name: String,
    pub kind: LayerKind,
    /// Architecture and Android API level the package is for; a device uses the layer only with a matching image.
    pub arch: Arch,
    pub api_level: u32,
    /// Partitions the layer adds files to (`product`, `system_ext`).
    pub partitions: Vec<String>,
    /// Apps it carries, by package name.
    pub packages: Vec<String>,
    /// Privileged permissions the service added to the package's allowlist.
    pub added_permissions: u32,
    pub source: LayerSource,
    /// Size of the layer image on disk.
    pub size_bytes: u64,
    /// Devices that use it.
    pub devices: u32,
    /// When it was added, Unix time in milliseconds.
    pub added_at_ms: u64,
    /// 1.9: set for a layer made from a recipe (ADR 0033).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<LayerRecipe>,
}

/// What a layer carries; clients show the limits of `google_services` with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    /// Google's apps (`com.google.android.gms`): not Play Protect certified, no Play Integrity.
    GoogleServices,
    /// Any other system apps and files.
    Files,
}

/// The package a layer was built from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerSource {
    /// File or folder name, without the path.
    pub name: String,
    /// SHA-256 of the file; absent for a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// Result of `layers.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerList {
    pub layers: Vec<LayerInfo>,
}

/// Params of `layers.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddParams {
    /// Absolute path of a package archive or folder on this machine (ADR 0012, "Sources").
    #[schemars(length(min = 1, max = 4096))]
    pub path: String,
    /// Shown name; absent: the package's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64))]
    pub name: Option<String>,
}

/// Params of `layers.refresh` (1.3, ADR 0016): a new layer from `layer` and the newer versions of its apps that
/// updated themselves on `device` (running, using the layer).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefreshParams {
    pub layer: LayerId,
    pub device: super::common::DeviceSelector,
    /// Shown name of the new layer; absent: the old one's with the day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64))]
    pub name: Option<String>,
}

/// Params of the methods that only name a layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerTarget {
    pub layer: LayerId,
}

/// Payload of `layer.add_progress`, at most twice a second while `layers.add` runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddProgress {
    /// The `path` of the call.
    pub path: String,
    /// `read`, `build` or `check`; 1.3 `layers.refresh`: `path` is the source layer's id, and `pull` comes first; 1.9
    /// `layers.build`: `check`, `read`, `build`.
    pub stage: String,
    #[schemars(range(max = 100))]
    pub percent: u8,
}

/// Payload of `layer.removed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerRemoved {
    pub id: LayerId,
    /// Name of the client that deleted it.
    pub by: String,
}
