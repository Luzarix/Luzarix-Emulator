// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! lea/1 1.8 downloads (ADR 0028, `docs/packs.md`): `catalog.list`, `images.pull`, `runtime.list`, `runtime.pull`,
//! `pull.cancel` and the event `pull.progress`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::Arch;
use super::session::HostOs;

/// What a catalog item installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PackKind {
    /// A runtime pack: `luzvm` and its helpers for one host.
    Runtime,
    /// An Android image.
    Image,
}

/// Params of `catalog.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogParams {
    /// Download the catalog again instead of the one kept since the last call.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refresh: bool,
}

/// Result of `catalog.list`: the newest release's catalog, verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// The download source the catalog came from (the setting `download.source`).
    pub source: String,
    /// The release's version (tag `v<release>`).
    pub release: String,
    /// `dev` or `stable`.
    pub channel: String,
    /// When the service downloaded it, Unix time in milliseconds.
    pub fetched_at_ms: u64,
    pub items: Vec<CatalogItem>,
}

/// One runtime pack or image a release carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogItem {
    pub kind: PackKind,
    pub id: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Host OS of a runtime pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<HostOs>,
    /// Host arch of a runtime pack, guest arch of an image.
    pub arch: Arch,
    /// Android release of an image (`17`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_level: Option<u32>,
    /// Lowest runtime version an image needs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires_runtime: Option<String>,
    /// Size once installed.
    pub size_bytes: u64,
    /// What a pull downloads.
    pub download_bytes: u64,
    /// This version is installed.
    pub installed: bool,
}

/// Params of `images.pull`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PullImageParams {
    /// Image id of the catalog (`android-17-x86_64-luz`).
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}$"))]
    pub image: String,
    /// A version the newest catalog lists; absent: its newest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[0-9A-Za-z._-]{1,32}$"))]
    pub version: Option<String>,
}

/// Params of `runtime.pull`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PullRuntimeParams {
    /// A version the newest catalog lists; absent: its newest runtime pack for this host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[0-9A-Za-z._-]{1,32}$"))]
    pub version: Option<String>,
}

/// One installed runtime pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimeInfo {
    /// `runtime-<os>-<arch>`.
    pub id: String,
    pub version: String,
    /// Its folder (`<data>/runtime-packs/<version>`); empty for a token below `manage` (1.9).
    pub path: String,
    pub size_bytes: u64,
    /// When it was installed, Unix time in milliseconds.
    pub installed_at_ms: u64,
    /// Devices start with this pack now.
    pub in_use: bool,
}

/// Where the runtime pack in use comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeOrigin {
    /// The newest installed pack.
    Installed,
    /// The setting `crosvm`.
    Settings,
    /// A development checkout's own build.
    Development,
}

/// The runtime pack devices start with now; a running device keeps the one it started with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimeInUse {
    pub origin: RuntimeOrigin,
    /// Its folder; empty for a token below `manage` (1.9).
    pub path: String,
    /// Absent when the folder has no `pack.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Result of `runtime.list`: newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimeList {
    pub runtimes: Vec<RuntimeInfo>,
    /// Absent when no runtime pack is installed or named: devices cannot start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_use: Option<RuntimeInUse>,
}

/// Params of `pull.cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PullTarget {
    /// The pull's item as `pull.progress` names it (`android-17-x86_64-luz@2026.12.6`).
    #[schemars(length(min = 1, max = 128))]
    pub item: String,
}

/// Payload of `pull.progress`: at most twice a second and on every stage change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PullProgress {
    /// `<id>@<version>`.
    pub item: String,
    pub kind: PackKind,
    /// `manifest`, `download`, `unpack`, `install`.
    pub stage: String,
    #[schemars(range(max = 100))]
    pub percent: u8,
    /// Bytes done of the stage: downloaded in `download`, written in `unpack`.
    pub bytes: u64,
    pub total: u64,
}
