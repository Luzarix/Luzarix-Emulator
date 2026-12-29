// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luz-config` 1.4: what the user may change about one device (`docs/config.md`).
//!
//! Every optional member falls back to the profile default (`profile.rs`); the resolved result must stay
//! inside `lvb/1` (`docs/board.md`).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::network::NetworkConfig;
use crate::profile::Profile;

/// Device configuration file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceConfig {
    /// Path or URL of `config.schema.json`, for editors; ignored by `luzvm`.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema_ref: Option<String>,
    /// Format version `1.<minor>`.
    #[schemars(regex(pattern = r"^1\.(0|[1-9][0-9]*)$"))]
    pub luz_config: String,
    pub profile: Profile,
    pub image: ImageRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemoryConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplayConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<GpuConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices: Option<OptionalDevices>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kernel: Option<KernelConfig>,
    /// Extra `androidboot.*` properties passed through bootconfig.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(extend("propertyNames" = { "pattern": r"^androidboot\.[A-Za-z0-9_.]+$" }))]
    pub boot_properties: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disks: Option<DiskConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_mode: Option<PowerMode>,
    /// 1.1: the device's network; absent means Wi-Fi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkConfig>,
    /// 1.1: one of the wallpaper variants the image offers (`docs/packs.md`); absent: a random one,
    /// chosen at creation and kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9_-]{0,31}$"))]
    pub wallpaper: Option<String>,
    /// 1.2: ids of the user's layers the device has, lowest first (ADR 0012, `lea/1` `layers.*`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(
        length(max = 8),
        inner(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}$"))
    )]
    pub layers: Vec<String>,
    /// 1.4: `false` closes root for programs and people: `adb root` and `su` refuse (ADR 0030). A safety switch, not a
    /// disguise: the image stays a debug build and says so. Absent: root is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<bool>,
    /// 1.4: optional apps of the image the device has (`clock`; the image's features `app_<name>`, ADR 0051). Absent: none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16), inner(regex(pattern = r"^[a-z][a-z0-9_]{0,27}$")))]
    pub apps: Vec<String>,
    /// 1.4: IANA time zone (`Europe/Berlin`). Absent: that of the place the device goes online from (ADR 0053).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(
        length(max = 64),
        regex(pattern = r"^[A-Za-z]+(/[A-Za-z0-9_+-]+){0,2}$")
    )]
    pub time_zone: Option<String>,
    /// 1.4: what the service does when the device fails or freezes (ADR 0046).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<RecoveryConfig>,
}

impl DeviceConfig {
    /// Whether a booted device that ended by a failure is started again; absent means yes.
    pub fn restarts_after_failure(&self) -> bool {
        self.recovery.and_then(|r| r.after_failure).unwrap_or(true)
    }

    /// Whether a device that does not respond is ended and started again; absent means no.
    pub fn restarts_when_frozen(&self) -> bool {
        self.recovery.and_then(|r| r.when_frozen).unwrap_or(false)
    }
}

/// When the service starts a device again on its own (ADR 0046).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryConfig {
    /// A booted device whose virtual machine ended by a failure (a lost graphics card, a crash). Absent: on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_failure: Option<bool>,
    /// A booted device that answers nothing for 60 seconds is ended and started again. Absent: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_frozen: Option<bool>,
}

/// Which Android image the device boots (`docs/packs.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageRef {
    /// Image pack id (`android-17-x86_64-none`).
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}$"))]
    pub id: String,
    /// Pack version; absent means the newest installed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// vCPU count and features hidden from the guest (compatibility tests).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CpuConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 8))]
    pub count: Option<u8>,
    /// CPUID / ID register features masked out (`avx512f`, `sha`); required `lvb/1` features cannot be hidden.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(regex(pattern = r"^[a-z0-9_]+$")))]
    pub hidden_features: Vec<String>,
}

/// Guest memory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MemoryConfig {
    /// Multiple of 256.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1024, max = 65536))]
    pub size_mib: Option<u32>,
}

/// Main display.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisplayConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 320, max = 7680))]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 320, max = 7680))]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 120, max = 640))]
    pub dpi: Option<u16>,
    /// 30, 60, 90 or 120. 30 is a display of 60 Hz on which Android renders at most 30 frames a second (ADR 0042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 30, max = 120))]
    pub refresh_hz: Option<u16>,
    /// 1.1: the screen never goes dark — no timeout, no lock screen, the power key does nothing
    /// (ADR 0007, 0008); for a device on a desk in a window. Absent: off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_on: Option<bool>,
}

/// Graphics path of the guest. The values of 1.0–1.2 are still read: `2d` = `guest-cpu`,
/// `gfxstream` = `gpu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum GpuMode {
    /// 1.3: `gpu` when the host can render the guest (a GPU with Vulkan), otherwise `guest-cpu`;
    /// a device that cannot start on the GPU starts on `guest-cpu` with a notice.
    #[serde(rename = "auto")]
    Auto,
    /// The host GPU renders: the guest's ANGLE on the gfxstream Vulkan driver, the host's Vulkan driver.
    #[serde(rename = "gpu", alias = "gfxstream")]
    Gpu,
    /// 1.3: the same stream rendered by SwiftShader on the host.
    #[serde(rename = "host-cpu")]
    HostCpu,
    /// SwiftShader in the guest, 2D scanout (phase A; works everywhere).
    #[serde(rename = "guest-cpu", alias = "2d")]
    GuestCpu,
}

/// GPU choice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GpuConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<GpuMode>,
}

/// Optional `lvb/1` devices switched on or off; absent means the profile default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptionalDevices {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wifi: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ethernet: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balloon: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gamepad: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pvpanic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uart: Option<bool>,
    /// 1.4: the host's graphics card decodes the videos of apps (ADR 0041).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_decoding: Option<bool>,
}

/// Kernel parameters appended to the board command line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KernelConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1, max = 256)))]
    pub extra_cmdline: Vec<String>,
}

/// Sizes of per-device disks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiskConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 2048, max = 262_144))]
    pub userdata_size_mib: Option<u32>,
}

/// Power mode of the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PowerMode {
    Performance,
    Balanced,
    Eco,
}
