// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `profiles.list` (1.9): what each profile of `luz-config` stands for, so that no client keeps a copy of the numbers.

use luz_config::config::{
    CpuConfig, DiskConfig, DisplayConfig, GpuConfig, MemoryConfig, OptionalDevices, PowerMode,
};
use luz_config::profile::Profile;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Result of `profiles.list`, from the least demanding profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileList {
    pub profiles: Vec<ProfileInfo>,
}

/// One profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileInfo {
    /// `luz-config` `profile`.
    pub id: Profile,
    /// The most virtual processors a device of the profile may have.
    pub cpu_limit: u8,
    pub defaults: ProfileValues,
}

/// The profile's values as members of `luz-config`: a client puts them into a new device's configuration as they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileValues {
    pub cpu: CpuConfig,
    pub memory: MemoryConfig,
    pub display: DisplayConfig,
    pub gpu: GpuConfig,
    pub devices: OptionalDevices,
    pub disks: DiskConfig,
    pub power_mode: PowerMode,
}

impl From<Profile> for ProfileInfo {
    fn from(id: Profile) -> ProfileInfo {
        let given = id.defaults();
        let devices = given.devices;
        ProfileInfo {
            id,
            cpu_limit: given.cpu_limit,
            defaults: ProfileValues {
                cpu: CpuConfig {
                    count: Some(given.cpu_count),
                    ..Default::default()
                },
                memory: MemoryConfig {
                    size_mib: Some(given.memory_mib),
                },
                display: DisplayConfig {
                    width: Some(given.width),
                    height: Some(given.height),
                    dpi: Some(given.dpi),
                    refresh_hz: Some(given.refresh_hz),
                    keep_on: None,
                },
                gpu: GpuConfig {
                    mode: Some(given.gpu),
                },
                devices: OptionalDevices {
                    wifi: Some(devices.wifi),
                    ethernet: Some(devices.ethernet),
                    balloon: Some(devices.balloon),
                    sound: Some(devices.sound),
                    gamepad: Some(devices.gamepad),
                    pvpanic: Some(devices.pvpanic),
                    uart: Some(devices.uart),
                    video_decoding: Some(devices.video_decoding),
                },
                disks: DiskConfig {
                    userdata_size_mib: Some(given.userdata_mib),
                },
                power_mode: given.power_mode,
            },
        }
    }
}
