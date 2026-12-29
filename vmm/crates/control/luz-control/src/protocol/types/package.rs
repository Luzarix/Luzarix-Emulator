// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `agent.package.*` (1.7, ADR 0016): the APKs of an app installed on the device, read through the agent — the
//! newer versions of a layer's apps that updated themselves there.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params of `agent.package.files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageParams {
    #[schemars(length(min = 1, max = 256), regex(pattern = r"^[A-Za-z0-9._]+$"))]
    pub package: String,
}

/// One APK of the package's active install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageFile {
    /// `base.apk` or a split (`split_config.x86_64.apk`).
    pub name: String,
    pub size: u64,
}

/// Result of `agent.package.files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageFiles {
    pub package: String,
    /// The active install is an update in `/data/app` over the system copy.
    pub updated: bool,
    pub files: Vec<PackageFile>,
}

/// Params of `agent.package.read`: a part of one of the package's APKs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageReadParams {
    #[schemars(length(min = 1, max = 256), regex(pattern = r"^[A-Za-z0-9._]+$"))]
    pub package: String,
    /// A `name` of `agent.package.files`.
    #[schemars(length(min = 1, max = 256))]
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    /// At most 262144 (256 KiB, the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 262_144))]
    pub length: Option<u32>,
}

/// Result of `agent.package.read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageChunk {
    /// The bytes, base64 (RFC 4648, padded).
    pub data: String,
    /// The part ends the file.
    pub eof: bool,
}
