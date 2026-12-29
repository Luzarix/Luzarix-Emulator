// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices.*`: the user's devices, their settings and their lifecycle.

use luz_config::config::DeviceConfig;
pub use luz_control::protocol::types::graphics::{GraphicsChoice, GraphicsMode, VmGraphics};
pub use luz_control::protocol::types::health::{HealthIssue, HealthKind};
pub use luz_control::protocol::types::vm::VmRestored;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::{DeviceName, DeviceSelector, Labels, labels_schema};

/// One device as every client sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceInfo {
    /// UUID, fixed for the device's life.
    pub id: String,
    pub name: DeviceName,
    #[serde(default, skip_serializing_if = "Labels::is_empty")]
    #[schemars(schema_with = "labels_schema")]
    pub labels: Labels,
    /// Name of the client that created it (`luzarix-manager`, `luzctl`, `luzarix-engine`).
    pub creator: String,
    /// Unix time in milliseconds.
    pub created_at_ms: u64,
    /// The device's settings (`docs/config.md`); 1.9: for a token below `manage` without the user name and the password of
    /// its proxy.
    pub config: DeviceConfig,
    pub state: DeviceState,
    /// 127.0.0.1 port of the device's ADB bridge, assigned at creation from the service's range and kept.
    pub adb_port: u16,
    /// Name of the client that started the running instance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// While `booting`: how far the boot is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<BootProgress>,
    /// Duration of the last completed boot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_ms: Option<u64>,
    /// Why the last start failed or the device stopped on its own; cleared by the next start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// 1.2: trouble inside Android since the running instance started (LVMP 1.6 `vm.health`), the most recent
    /// first; cleared by the next start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub health: Vec<HealthIssue>,
    /// 1.4: how the running instance draws (LVMP 1.8 `vm.status` `graphics`, ADR 0018); kept after a stop until
    /// the next start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics: Option<VmGraphics>,
    /// 1.9: made from its image's prepared disk (ADR 0029): its first start skips the work of a first start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prepared: bool,
    /// 1.9: with `stopped`: suspended (`devices.suspend`, a loaded snapshot); the next start goes on from there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suspended: bool,
    /// 1.9: the running instance found a saved state at its start: whether Android went on from it, or why it booted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored: Option<VmRestored>,
    /// 1.9: what a person should know about the running instance (ADR 0046); goes with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<DeviceNotice>,
}

/// Something about a running device that is no error (1.9, ADR 0046).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceNotice {
    pub kind: NoticeKind,
    /// One line, in English.
    pub message: String,
}

/// What a notice is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    /// More devices run than the computer runs well (`host.check` `limits`).
    HostIsFull,
}

/// Lifecycle state of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    Stopped,
    /// The runtime is starting; the VM has not booted the kernel yet.
    Starting,
    /// The guest boots (`progress`).
    Booting,
    /// Android has booted; `device.call` works.
    Running,
    Stopping,
}

/// The stage of the guest's boot (LVMP 1.4 `vm.boot_progress`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootProgress {
    /// LVMP stage: `vm`, `kernel`, `init`, `system`, `zygote`, `graphics`, `framework`, `completed`.
    pub stage: String,
    #[schemars(range(max = 100))]
    pub percent: u8,
    pub elapsed_ms: u64,
    /// The boot time expected on this host, from earlier boots.
    pub expected_ms: u64,
}

/// Result of `devices.list`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceList {
    pub devices: Vec<DeviceInfo>,
}

/// Params of `devices.create`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateParams {
    pub name: DeviceName,
    #[serde(default, skip_serializing_if = "Labels::is_empty")]
    #[schemars(schema_with = "labels_schema")]
    pub labels: Labels,
    pub config: DeviceConfig,
    /// 1.9: `false`: start from the plain image even when it is prepared; default `true` (`docs/api.md`, "Prepared
    /// images").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared: Option<bool>,
}

/// Params of `devices.update`: only the members given change. A new `config` replaces the old one whole
/// and needs the device stopped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateParams {
    pub device: DeviceSelector,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<DeviceName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(schema_with = "optional_labels_schema")]
    pub labels: Option<Labels>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<DeviceConfig>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
}

/// Params of `devices.clone`: a stopped device copied under a new name with its own identity
/// (Android ID, serial, per-app ids reset at the first boot).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CloneParams {
    pub device: DeviceSelector,
    pub name: DeviceName,
    #[serde(default, skip_serializing_if = "Labels::is_empty")]
    #[schemars(schema_with = "labels_schema")]
    pub labels: Labels,
}

/// Params of `devices.start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LaunchParams {
    pub device: DeviceSelector,
    /// 1.9: boot a suspended device instead of going on; what it was suspended with is dropped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cold: bool,
    /// 1.9: Android is shut down when no connection of a client with this client's name is left for 15 s. For a program whose
    /// devices are not to outlive it, however it ends. Counts until the device stops.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_with_client: bool,
}

/// Params of `devices.stop`: Android shuts down cleanly; after `timeout_ms` the VM is killed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StopParams {
    pub device: DeviceSelector,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1000, max = 120_000))]
    pub timeout_ms: Option<u32>,
}

/// Payload of `device.state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StateChange {
    /// Device id.
    pub device: String,
    pub state: DeviceState,
    /// Name of the client whose call caused the change; absent when the device changed on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// With `running`: how long the boot took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_ms: Option<u64>,
    /// With `stopped` after a failure: why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// 1.5: with `stopped` when the device ended on its own for a known cause (ADR 0021).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<StopCause>,
    /// 1.5: with the `starting` the service begins on its own after such an end (`by` absent, ADR 0021).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart: Option<Restart>,
}

/// Why a device ended on its own (1.5, ADR 0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StopCause {
    /// The host's graphics card was reset or removed under the device; a booted device is started again.
    GpuLost,
    /// 1.9: a process of the virtual machine, or the runtime that runs it, ended with an error or crashed (ADR 0046).
    VmFailed,
    /// 1.9: the device answered nothing and the service ended it (`recovery.when_frozen`, ADR 0046).
    NotResponding,
}

/// A start the service began on its own (1.5, ADR 0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Restart {
    /// This restart's number in the current window, from 1.
    pub attempt: u32,
    /// How many restarts the window allows.
    pub of: u32,
    /// The pause before this start, in milliseconds.
    pub after_ms: u64,
}

/// Payload of `device.boot_progress`: on every stage and twice a second while the device boots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceBootProgress {
    /// Device id.
    pub device: String,
    /// As `BootProgress`.
    pub stage: String,
    #[schemars(range(max = 100))]
    pub percent: u8,
    pub elapsed_ms: u64,
    pub expected_ms: u64,
}

/// Payload of `device.health` (1.2): one issue of a running device with its count so far (LVMP 1.6
/// `vm.health_issue`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceHealth {
    /// Device id.
    pub device: String,
    pub issue: HealthIssue,
}

/// Payload of `device.graphics` (1.4): how a starting instance draws, once per start; `fallback` is a notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceGraphics {
    /// Device id.
    pub device: String,
    pub graphics: VmGraphics,
}

/// Payload of `device.removed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceRemoved {
    /// Device id.
    pub device: String,
    /// Name of the client that deleted it.
    pub by: String,
}

fn optional_labels_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let labels = labels_schema(generator);
    schemars::json_schema!({ "anyOf": [labels, { "type": "null" }] })
}
