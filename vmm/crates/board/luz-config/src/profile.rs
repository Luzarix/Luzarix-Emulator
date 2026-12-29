// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Profiles (`docs/board.md`, "Profiles") and their defaults.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::{GpuMode, PowerMode};

/// Usage profile of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    /// Weak PCs (6 GB RAM, 3 CPU, no GPU): one device.
    Minimal,
    /// Luzarix scenarios, many devices, no window.
    Automation,
    /// App testing: full hardware and signals, snapshots, faults.
    Testing,
    /// Heavy apps and games (stage B7).
    Performance,
}

/// Optional devices a profile switches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceDefaults {
    pub wifi: bool,
    pub ethernet: bool,
    pub balloon: bool,
    pub sound: bool,
    pub gamepad: bool,
    pub pvpanic: bool,
    pub uart: bool,
    /// Off in every profile: it costs the computer more than Android's own decoders (ADR 0041, "Measured").
    pub video_decoding: bool,
}

/// Values a configuration gets when it leaves a member out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileDefaults {
    pub cpu_count: u8,
    /// Most vCPUs the profile allows.
    pub cpu_limit: u8,
    pub memory_mib: u32,
    pub width: u32,
    pub height: u32,
    pub dpi: u16,
    pub refresh_hz: u16,
    pub gpu: GpuMode,
    pub devices: DeviceDefaults,
    pub userdata_mib: u32,
    pub power_mode: PowerMode,
}

/// One size for every profile: the file grows with what Android keeps in it, and an image's prepared disk (ADR 0029)
/// serves only devices of its own size.
const USERDATA_MIB: u32 = 16384;

const NONE: DeviceDefaults = DeviceDefaults {
    wifi: false,
    ethernet: false,
    balloon: false,
    sound: false,
    gamepad: false,
    pvpanic: true,
    uart: false,
    video_decoding: false,
};

const ALL: DeviceDefaults = DeviceDefaults {
    wifi: true,
    ethernet: true,
    balloon: true,
    sound: true,
    gamepad: false,
    pvpanic: true,
    uart: false,
    video_decoding: false,
};

impl Profile {
    /// Every profile, from the least demanding one.
    pub const ALL: [Profile; 4] = [
        Self::Minimal,
        Self::Automation,
        Self::Testing,
        Self::Performance,
    ];

    /// Defaults of this profile.
    pub fn defaults(self) -> ProfileDefaults {
        match self {
            Self::Minimal => ProfileDefaults {
                cpu_count: 2,
                cpu_limit: 2,
                memory_mib: 2048,
                width: 720,
                height: 1280,
                dpi: 320,
                refresh_hz: 30,
                gpu: GpuMode::Auto,
                devices: DeviceDefaults {
                    balloon: true,
                    ..NONE
                },
                userdata_mib: USERDATA_MIB,
                power_mode: PowerMode::Eco,
            },
            Self::Automation => ProfileDefaults {
                refresh_hz: 60,
                devices: DeviceDefaults {
                    wifi: true,
                    ..Self::Minimal.defaults().devices
                },
                power_mode: PowerMode::Balanced,
                cpu_limit: 8,
                ..Self::Minimal.defaults()
            },
            Self::Testing => ProfileDefaults {
                cpu_count: 4,
                memory_mib: 4096,
                width: 1080,
                height: 1920,
                dpi: 420,
                devices: ALL,
                ..Self::Automation.defaults()
            },
            Self::Performance => ProfileDefaults {
                height: 2400,
                refresh_hz: 120,
                devices: DeviceDefaults {
                    gamepad: true,
                    ..ALL
                },
                power_mode: PowerMode::Performance,
                ..Self::Testing.defaults()
            },
        }
    }
}
