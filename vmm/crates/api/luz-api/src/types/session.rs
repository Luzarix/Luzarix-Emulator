// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `session.*` and `service.*`: the handshake of every connection and the service itself.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::access::Rights;
use super::common::Arch;

/// Params of `session.hello`, the first request on every connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HelloParams {
    /// Client name and version (`luzarix-manager/0.2.0`, `luzctl/0.1.0`); the part before `/` is the
    /// client's name, recorded as the creator of the devices it creates.
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}(/[0-9A-Za-z.+_-]{1,32})?$"))]
    pub client: String,
    /// API versions the client speaks, preferred first (`1.0`).
    #[schemars(length(min = 1), inner(regex(pattern = r"^[0-9]+\.[0-9]+$")))]
    pub versions: Vec<String>,
    /// Event names to receive on this connection; empty means none. Device LVMP events come through
    /// `device.subscribe`.
    #[serde(default)]
    pub events: Vec<String>,
}

/// Result of `session.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HelloResult {
    /// API version chosen for this connection.
    pub version: String,
    /// Service name and version (`luzd/0.1.0`).
    pub server: String,
    /// The client's name as the service records it (`luzarix-manager`).
    pub client: String,
    /// Methods this client may call: those the service implements, over the network those its token allows. A call outside
    /// the list fails with `method_not_found` or `not_permitted`.
    pub methods: Vec<String>,
    /// Events this service can send to it.
    pub events: Vec<String>,
    /// 1.9: over the network, what the client's token allows (ADR 0044); absent on the computer of the service itself,
    /// which has no levels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<Rights>,
}

/// Result of `service.info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceInfo {
    /// Service name and version (`luzd/0.1.0`).
    pub server: String,
    /// API versions the service speaks.
    pub versions: Vec<String>,
    pub host: HostInfo,
    /// The user's data folder: devices, images, settings, logs. Empty for a token below `manage` (1.9).
    pub data_dir: String,
    /// The folder images are installed into, one folder per image id (1.8); empty from an older service and for a token
    /// below `manage`.
    #[serde(default)]
    pub images_dir: String,
    pub devices: DeviceCounts,
    /// Clients connected now, this one included.
    pub clients: u32,
    /// When the service started, Unix time in milliseconds.
    pub started_at_ms: u64,
    /// What runs the devices: `luzvm`.
    pub runtime: String,
    /// What is missing for devices to start (1.8); empty: they can. An older service leaves it out.
    #[serde(default)]
    pub problems: Vec<Problem>,
}

/// One thing that keeps devices from starting (1.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    /// `runtime_program` (no `luzvm`), `runtime_pack` (no runtime pack: `runtime.pull` installs one),
    /// `images_folder` (no images folder: `images.pull` and `images.import` create it), and of the computer itself (1.9)
    /// `virtualization_off`, `hypervisor_feature`, `hypervisor_idle`. Unknown ids are shown by their message.
    pub id: String,
    /// For people, in English.
    pub message: String,
}

impl Problem {
    pub fn new(id: &str, message: impl Into<String>) -> Problem {
        Problem {
            id: id.into(),
            message: message.into(),
        }
    }
}

/// The host the service runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostInfo {
    pub os: HostOs,
    pub arch: Arch,
    /// Whether the hypervisor can run a device now (the readiness check's verdict).
    pub hypervisor_ready: bool,
}

/// Host operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HostOs {
    Windows,
    Macos,
}

/// How many devices the user has and how many run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceCounts {
    pub total: u32,
    pub running: u32,
}

/// Params of `service.shutdown`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShutdownParams {
    /// Stop every running device first; without it the call fails with `busy` while devices run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_devices: bool,
}
