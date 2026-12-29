// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `app.install`, `file.put`, `transfer.*` (1.12, ADR 0032): files of this computer go into the running device. The
//! runtime reads them itself, so these methods are for local clients only.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params of `app.install`: one app, as one APK or as the APKs of its splits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppInstallParams {
    /// Absolute paths of APKs on the computer that runs the device.
    #[schemars(length(min = 1, max = 64))]
    pub files: Vec<String>,
    /// The client's name of this transfer, for its progress events and `transfer.cancel`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64), regex(pattern = r"^[A-Za-z0-9._-]+$"))]
    pub request: Option<String>,
}

/// Result of `app.install`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppInstallResult {
    pub package: String,
    pub version_name: String,
    pub version_code: u64,
    /// The app was installed before.
    pub updated: bool,
}

/// Params of `file.put`: one file into the device's Download folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilePutParams {
    /// Absolute path of a file on the computer that runs the device.
    #[schemars(length(min = 1, max = 32_768))]
    pub file: String,
    /// As in `app.install`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64), regex(pattern = r"^[A-Za-z0-9._-]+$"))]
    pub request: Option<String>,
}

/// Result of `file.put`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilePutResult {
    /// The name the file has in Download: another one than asked when that was taken.
    pub name: String,
}

/// Params of `transfer.cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferId {
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
}

/// Payload of `transfer.progress`, at most twice a second.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferProgress {
    /// `request` of the call, or a name the runtime chose.
    pub id: String,
    /// The file that is being sent.
    pub name: String,
    /// Of all the bytes of the transfer; at 100 an installation still has to be done by Android.
    pub percent: u8,
}
