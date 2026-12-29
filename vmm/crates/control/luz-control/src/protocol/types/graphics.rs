// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Graphics of the device (1.8, ADR 0018): what the settings ask for, what the device runs with, on which host GPU
//! and why — `vm.status` `graphics`; the service's host check reuses `GpuInfo`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a device's settings ask for (`luz-config` `gpu.mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GraphicsChoice {
    /// The GPU when the host can render the guest, otherwise the processor.
    Auto,
    Gpu,
    HostCpu,
    GuestCpu,
}

/// What a running device draws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GraphicsMode {
    /// The host GPU renders (gfxstream on the host's Vulkan driver).
    Gpu,
    /// SwiftShader on the host renders the same stream.
    HostCpu,
    /// SwiftShader in the guest (2D scanout).
    GuestCpu,
}

/// Kind of a Vulkan device (`VkPhysicalDeviceType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GpuKind {
    Integrated,
    Discrete,
    Virtual,
    Cpu,
    Other,
}

/// One Vulkan device of the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GpuInfo {
    pub name: String,
    pub kind: GpuKind,
    /// PCI vendor and device id.
    pub vendor_id: u32,
    pub device_id: u32,
    /// Driver version as its vendor writes it (`610.88` for NVIDIA).
    pub driver: String,
    /// Vulkan version of the driver (`1.4.341`).
    pub vulkan: String,
    /// The adapter's LUID (`0x…`), where the driver reports one: shared textures live on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub luid: Option<String>,
    /// The driver can share frames as D3D11 textures (external memory and semaphores, ADR 0017).
    pub texture_frames: bool,
    /// A known problem of this driver (the runtime's list); `auto` does not use the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
}

/// `vm.status` `graphics` (1.8): how the running device draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VmGraphics {
    pub requested: GraphicsChoice,
    pub mode: GraphicsMode,
    /// Why this mode, in English (`chosen`, the GPU's name, `no hardware GPU with Vulkan`, …).
    pub reason: String,
    /// The host GPU that renders, with `gpu` (boxed: device events stay small).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu: Option<Box<GpuInfo>>,
    /// Set when `auto` found a GPU and could not use it: what went wrong. Clients show it as a notice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
}
