// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `vm.*`: lifecycle, statistics, power mode and time of the VM.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::graphics::VmGraphics;

/// Lifecycle state of the VM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VmState {
    /// The process assembles the board.
    Starting,
    /// vCPUs run; Android has not reported boot completion yet.
    Booting,
    /// Android reported `sys.boot_completed`.
    Running,
    /// vCPUs are stopped by `vm.pause`, host sleep or a snapshot.
    Paused,
    /// Shutdown requested; waiting for the guest.
    Stopping,
    /// The guest powered off.
    Stopped,
    /// The guest panicked or the VM hit a fatal error.
    Crashed,
}

/// Result of `vm.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmStatusResult {
    pub state: VmState,
    /// Time since the process started, in milliseconds.
    pub uptime_ms: u64,
    pub boot_completed: bool,
    /// Host TCP port of the guest ADB daemon, once the vsock bridge is up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adb_port: Option<u16>,
    /// Process id of `luzvm`.
    pub pid: u32,
    /// 1.8: how the device draws (ADR 0018).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics: Option<VmGraphics>,
    /// 1.9: the power mode of the render rate (ADR 0022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<VmPower>,
    /// 1.12: the videos of the device's apps are decoded by the host (ADR 0041); absent with an image that cannot, and
    /// with `devices.video_decoding: false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<VmVideo>,
    /// 1.12: this start found a saved state (ADR 0040); absent after an ordinary start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored: Option<VmRestored>,
}

/// A video format the host decodes for the device's apps (1.12, ADR 0041).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodec {
    /// H.264.
    Avc,
    Hevc,
    Vp9,
    Av1,
}

/// Decoding by the host's graphics card (1.12, ADR 0041). Android decodes every other format by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmVideo {
    /// Absent until the graphics card has been asked, a few seconds after the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codecs: Option<Vec<VideoCodec>>,
    /// Why the host decodes nothing, or the last failure of the process that decodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// 1.12: what became of the saved state a start found (`vm.suspend`, a loaded snapshot).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmRestored {
    /// Android went on where it was; `false`: it booted from the disk instead.
    pub resumed: bool,
    /// Why the saved state could not be used, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    /// With `resumed`: from the start of the runtime to the first answer of Android.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_ms: Option<u64>,
}

/// Params of `vm.shutdown`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShutdownParams {
    /// How long to wait for the guest before the VM is stopped hard; default 15000.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1000, max = 120_000))]
    pub timeout_ms: Option<u32>,
}

/// Result of `vm.stats`: what the device's processes take of the host. A member the VMM does not count is absent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmStatsResult {
    pub cpu: CpuStats,
    pub memory: MemoryStats,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk: Option<TrafficStats>,
    /// `net.stats` tells more with the own network stack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<TrafficStats>,
}

/// CPU part of `vm.stats`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CpuStats {
    pub vcpus: u8,
    /// Host CPU time of the device since the last `vm.stats`, percent of one core; at first, since its start.
    pub usage_percent: f32,
    /// vCPU exits per second over the last second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exits_per_second: Option<u64>,
}

/// Memory part of `vm.stats`, in MiB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MemoryStats {
    pub guest_mib: u32,
    /// Host memory the device holds now: the guest's and that of the programs that run it.
    pub host_resident_mib: u32,
    /// Memory returned to the host by the balloon and free page reporting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balloon_mib: Option<u32>,
}

/// Byte counters since start (disk: read / written; network: received / sent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrafficStats {
    pub read_bytes: u64,
    pub write_bytes: u64,
}

/// Power mode of the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PowerMode {
    Performance,
    Balanced,
    Eco,
}

/// Params of `vm.power_mode.set` (1.9: the render rate, ADR 0022; 1.11: the host processor's share too, ADR 0030).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PowerModeParams {
    /// The mode the device keeps while the runtime runs; null or absent: chosen again from who watches.
    #[serde(default)]
    pub mode: Option<PowerMode>,
}

/// The host processor's share of a device (1.11, ADR 0030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VmProcessor {
    /// As the device was started: somebody watches it or works with it, or its lowest mode is `performance`.
    Usual,
    /// Idle, lowest mode `balanced`: after the user's programs.
    Reduced,
    /// Idle, lowest mode `eco`: also at a low clock (Windows: EcoQoS).
    Economy,
}

/// 1.9: the power mode of the device (`vm.status` `power`, result of `vm.power_mode.set`; ADR 0022, 0030).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmPower {
    /// The mode Android renders at now: `performance` = the display's rate, `balanced` its half, `eco` its third
    /// (never below 20 Hz).
    pub mode: PowerMode,
    /// A client chose the mode (`vm.power_mode.set`); otherwise the runtime follows who watches.
    pub pinned: bool,
    /// A consumer is registered in the device's frame ring: someone shows or encodes the screen.
    pub watched: bool,
    /// The lowest mode the device drops to (`luz-config` `power_mode`).
    pub floor: PowerMode,
    /// The render rate asked of Android, Hz.
    pub render_hz: u16,
    /// 1.11: the share of the host's processor the device has now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processor: Option<VmProcessor>,
}

/// Result of `vm.time.sync`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimeSyncResult {
    /// Guest clock minus host clock before the sync, in milliseconds.
    pub offset_ms_before: i64,
}

/// Payload of the `vm.state_changed` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StateChange {
    pub state: VmState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Payload of the `vm.boot_completed` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootCompleted {
    /// From the start of the process to `sys.boot_completed`, in milliseconds.
    pub boot_ms: u64,
}

/// A stage of the guest's boot, in order (lvmp 1.4, ADR 0007).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BootStage {
    /// The VM process runs; the guest has printed nothing yet.
    Vm,
    /// The guest kernel starts.
    Kernel,
    /// Android's first-stage init mounts the system.
    Init,
    /// Second-stage init starts the system services.
    System,
    /// Zygote starts the Java runtime.
    Zygote,
    /// SurfaceFlinger and the boot animation run.
    Graphics,
    /// `system_server` starts the framework.
    Framework,
    /// `sys.boot_completed`.
    Completed,
}

/// Payload of the `vm.boot_progress` event: sent on every stage and about twice a second until the
/// boot completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootProgress {
    pub stage: BootStage,
    /// Estimate of the whole boot done, from the stages reached and the device's previous boot.
    #[schemars(range(max = 100))]
    pub percent: u8,
    /// Since the VM process started.
    pub elapsed_ms: u64,
    /// The boot's expected length (the device's previous boot, or a default for a first boot).
    pub expected_ms: u64,
}

/// Payload of the `vm.guest_panic` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GuestPanic {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
