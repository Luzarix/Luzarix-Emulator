// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `images.*`: the Android images installed for the user (`docs/packs.md`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::{Arch, ImageSelector};

/// One installed image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageInfo {
    /// Image id (`android-17-x86_64-luz`); `luz-config` names it in `image.id`.
    pub id: String,
    pub version: String,
    /// Android release (`17`).
    pub android: String,
    pub api_level: u32,
    pub arch: Arch,
    /// What the image carries beyond AOSP (`luz` for ours, the importer's words for an imported one).
    pub variant: String,
    pub description: String,
    pub source: ImageSource,
    /// Size on disk.
    pub size_bytes: u64,
    /// Wallpaper variants the image offers (`luz-config` `wallpaper`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wallpapers: Vec<String>,
    /// 1.1: what the image's own software supports (`docs/packs.md`); `layers`: it mounts a device's layers. Of an
    /// image with `made_of`, `agent` says that the agent is in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    /// 1.1: the test boot of an imported image (ADR 0013); absent when it was not checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<BootCheck>,
    /// 1.9: the image's prepared disk (`images.prepare`, ADR 0029); absent without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared: Option<PreparedDisk>,
    /// 1.9: the parts of an image put together from a system image and an installed one (ADR 0047); absent for others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_of: Option<MadeOf>,
    /// Devices that boot this image.
    pub devices: u32,
    /// When it was installed, Unix time in milliseconds.
    pub installed_at_ms: u64,
}

/// 1.9: a user's system image over the board of an installed image (ADR 0047).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MadeOf {
    /// Id of the image whose kernel, ramdisks and vendor part it has; that image cannot be deleted before this one.
    pub base: String,
    pub base_version: String,
    /// Name of the user's file.
    pub system: String,
    /// The build id the system states (`ro.build.id`).
    pub build: String,
    /// What works differently or not at all, in sentences for the user.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// 1.9: a disk of the image on which Android already did the work of its first start (ADR 0029).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreparedDisk {
    /// Unix time in milliseconds.
    pub prepared_at_ms: u64,
    /// What it takes on the disk; a device made from it takes as much more.
    pub size_bytes: u64,
}

/// How the test boot of an imported image went (ADR 0013).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootCheck {
    /// Android came up on the board.
    pub boots: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_ms: Option<u64>,
    /// The last boot stage reached (`docs/lvmp.md`, `vm.boot_progress`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Why it did not boot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// When it was checked, Unix time in milliseconds.
    pub checked_at_ms: u64,
}

/// Where an image came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageSource {
    /// Luzarix's catalog: a signed manifest and SHA-256 of every file.
    Catalog,
    /// Imported by the user (`images.import`): the user's own build or a compatible image.
    Imported,
}

/// Result of `images.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageList {
    pub images: Vec<ImageInfo>,
}

/// Params of `images.import`; the accepted layouts: ADR 0013, and ADR 0047 for a system image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportParams {
    /// Absolute path of an image folder or archive on this machine; with `base`, of a system image.
    #[schemars(length(min = 1, max = 4096))]
    pub path: String,
    /// 1.9: `path` is a system image alone (a Generic System Image), raw or sparse, also packed in `gz` or in a `zip`;
    /// the result has its system and the kernel, ramdisks and vendor part of this installed image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<ImageSelector>,
    /// Id to install it under; absent: derived from the image's own properties.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}$"))]
    pub id: Option<String>,
    /// 1.1: boot the image once on a throwaway device and keep the report (`ImageInfo.check`); default `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_boot: Option<bool>,
}

/// Payload of `image.import_progress`, at most twice a second while an import runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportProgress {
    /// The `path` of the import.
    pub path: String,
    /// `check`, `copy`, `index`; 1.1: `boot`; 1.9: `unpack` before them, for a packed system image.
    pub stage: String,
    #[schemars(range(max = 100))]
    pub percent: u8,
}

/// Params of `images.prepare` (1.9, ADR 0029).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrepareParams {
    pub image: ImageSelector,
    /// Prepare it anew when it already is; without it a prepared image is returned as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

/// Payload of `image.prepare_progress` (1.9), at most twice a second and on every stage change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PrepareProgress {
    /// Image id.
    pub image: String,
    pub version: String,
    /// `boot`: Android's first start; `settle`: its work after the start; `stop`: it powers off; `keep`: the disk is
    /// put away.
    pub stage: String,
    /// Of the stage.
    #[schemars(range(max = 100))]
    pub percent: u8,
}

/// Payload of `image.removed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageRemoved {
    pub id: String,
    pub version: String,
    /// Name of the client that deleted it.
    pub by: String,
}
