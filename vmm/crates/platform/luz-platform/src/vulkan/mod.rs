// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The host's Vulkan devices, in the loader's order (the order gfxstream indexes), as the drivers report them.

#[cfg(windows)]
mod structs;
#[cfg(windows)]
mod windows;

/// One physical device. Numbers are Vulkan's own (`VkPhysicalDeviceProperties`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhysicalDevice {
    pub name: String,
    pub api_version: u32,
    pub driver_version: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    /// `VkPhysicalDeviceType`.
    pub device_type: u32,
    /// The adapter's locally unique id, when the driver says it (Vulkan 1.1).
    pub luid: Option<u64>,
    /// `VkDriverId`, 0 when the driver does not say.
    pub driver_id: u32,
    /// The driver version in the driver's own words; may be empty.
    pub driver_info: String,
    /// Names of the device extensions.
    pub extensions: Vec<String>,
}

/// Every physical device; empty without a Vulkan loader (and on systems this is not written for).
pub fn physical_devices() -> Vec<PhysicalDevice> {
    #[cfg(windows)]
    {
        windows::physical_devices().unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}
