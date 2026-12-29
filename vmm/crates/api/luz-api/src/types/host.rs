// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `host.check` (1.4, ADR 0018): is this computer ready for devices — the hypervisor, and what `auto` graphics
//! gives here. `encoders` (1.9, ADR 0048): what a screen stream can be sent as.

use luz_config::profile::Profile;
pub use luz_control::protocol::types::graphics::GpuInfo;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::types::stream::VideoCodec;

/// Params of `host.check`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckParams {
    /// Run every check again; otherwise the service answers with its last result.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refresh: bool,
}

/// Result of `host.check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostCheck {
    /// Unix time in milliseconds of the run this result comes from.
    pub checked_at_ms: u64,
    /// One row per check, for people.
    pub checks: Vec<CheckRow>,
    pub gpu: HostGpu,
    /// The encoder each codec of a screen stream gets with `auto` graphics, the best codec first (1.9). Each was tried with
    /// a picture; a codec that is missing cannot be sent.
    #[serde(default)]
    pub encoders: Vec<VideoEncoder>,
    /// 1.9: how many devices this computer runs (ADR 0046); absent when the system does not say its memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<HostLimits>,
}

/// An encoder of this computer (1.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VideoEncoder {
    pub codec: VideoCodec,
    pub name: String,
    pub hardware: bool,
}

/// What this computer has, and what a device of each profile gets here (1.9, ADR 0046).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostLimits {
    pub memory_mib: u64,
    /// Logical processors.
    pub processors: u32,
    /// Those of the fastest class, on a processor that has more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performance_processors: Option<u32>,
    /// Free on the disk of the data folder.
    pub data_free_mib: u64,
    /// The writing speed of that disk, from the last `host.check` with `refresh`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_write_mib_s: Option<u32>,
    pub profiles: Vec<ProfileLimit>,
}

/// One profile on this computer (1.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileLimit {
    pub profile: Profile,
    /// The size a device of the profile gets when it is created here.
    pub cpus: u8,
    pub memory_mib: u32,
    /// How many such devices run at once before the computer gets slow.
    pub fits_at_once: u32,
    /// What runs out first.
    pub bound_by: Bound,
}

/// What limits the number of devices (1.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Bound {
    Memory,
    Processor,
    GraphicsMemory,
    /// Free space on the disk of the data folder.
    Disk,
}

/// One check of `host.check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckRow {
    /// `hypervisor.present`, `hypervisor.functional`, `gpu.vulkan`.
    pub id: String,
    pub status: CheckStatus,
    /// One line, in English.
    pub message: String,
    /// What the user can do about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Outcome of one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    /// Devices work, slower or with less.
    Warning,
    /// Devices cannot start.
    Blocker,
    /// The check could not run.
    Unknown,
}

/// What `auto` graphics gives on this host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostGpu {
    pub tier: GpuTier,
    /// Why this tier, in English.
    pub reason: String,
    /// Every Vulkan device of the host, in the Vulkan loader's order.
    pub gpus: Vec<GpuInfo>,
    /// Index in `gpus` of the device `auto` renders on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<u32>,
    /// The functional check of the chosen device: gfxstream started on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe: Option<GpuProbe>,
    /// Video memory of the chosen device; `auto` uses the GPU only with 256 MB or more available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<GpuMemory>,
}

/// Video memory of a GPU, MB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GpuMemory {
    /// Its dedicated memory.
    pub total_mb: u32,
    /// The budget Windows gives a new process now (the dedicated memory less the other programs' use).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_mb: Option<u32>,
}

/// Graphics tier of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GpuTier {
    /// A GPU renders the devices.
    Vulkan,
    /// There is a GPU, but devices draw on the processor (an old or known-bad driver, a failed check).
    Compat,
    /// No GPU with Vulkan, or a runtime without the GPU backend: devices draw on the processor.
    Software,
}

/// Outcome of starting gfxstream on the chosen GPU.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GpuProbe {
    pub ok: bool,
    /// How long the start took.
    pub ms: u32,
    /// Why it failed: gfxstream's last error lines, or a failed device start recorded for this driver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The result is the one kept for this GPU, driver and runtime, not a new run.
    pub cached: bool,
}
