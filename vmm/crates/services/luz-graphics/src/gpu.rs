// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One Vulkan device of the host as the graphics choice sees it, and the texts of its versions.

use luz_platform::vulkan::PhysicalDevice;
use serde::{Serialize, Serializer};

/// Texture frames (ADR 0017): gfxstream imports the D3D11 textures and signals the D3D12 fence of the ring.
const TEXTURE_EXTENSIONS: [&str; 2] = [
    "VK_KHR_external_memory_win32",
    "VK_KHR_external_semaphore_win32",
];
pub const VK_API_1_1: u32 = (1 << 22) | (1 << 12);

/// `VkPhysicalDeviceType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Other,
    Integrated,
    Discrete,
    Virtual,
    Cpu,
}

impl Kind {
    fn of(device_type: u32) -> Kind {
        match device_type {
            1 => Self::Integrated,
            2 => Self::Discrete,
            3 => Self::Virtual,
            4 => Self::Cpu,
            _ => Self::Other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Other => "other",
            Self::Integrated => "integrated",
            Self::Discrete => "discrete",
            Self::Virtual => "virtual",
            Self::Cpu => "cpu",
        }
    }
}

/// One Vulkan device. It serializes as `GpuInfo` of LVMP 1.8 / lea/1 1.4; the loader index, the packed API
/// version and the driver id stay out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gpu {
    /// The loader's index, which gfxstream selects by.
    #[serde(skip)]
    pub index: u32,
    pub name: String,
    pub kind: Kind,
    pub vendor_id: u32,
    pub device_id: u32,
    pub driver: String,
    pub vulkan: String,
    pub texture_frames: bool,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "hex")]
    pub luid: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// The packed Vulkan version.
    #[serde(skip)]
    pub api: u32,
    /// `VkDriverId`, 0 when the driver does not say.
    #[serde(skip)]
    pub driver_id: u32,
}

fn hex<S: Serializer>(luid: &Option<u64>, serializer: S) -> Result<S::Ok, S::Error> {
    match luid {
        Some(luid) => serializer.serialize_str(&format!("0x{luid:x}")),
        None => serializer.serialize_none(),
    }
}

impl Gpu {
    /// The device at `index` of the loader's order.
    pub fn from_device(index: u32, device: &PhysicalDevice) -> Gpu {
        Gpu {
            index,
            name: device.name.clone(),
            kind: Kind::of(device.device_type),
            vendor_id: device.vendor_id,
            device_id: device.device_id,
            driver: driver_text(device.vendor_id, device.driver_version, &device.driver_info),
            vulkan: version_text(device.api_version),
            texture_frames: TEXTURE_EXTENSIONS
                .iter()
                .all(|wanted| device.extensions.iter().any(|name| name == wanted)),
            luid: device.luid,
            issue: None,
            api: device.api_version,
            driver_id: device.driver_id,
        }
    }

    pub fn is_hardware(&self) -> bool {
        matches!(self.kind, Kind::Integrated | Kind::Discrete)
    }
}

pub fn version_text(packed: u32) -> String {
    format!(
        "{}.{}.{}",
        packed >> 22,
        (packed >> 12) & 0x3FF,
        packed & 0xFFF
    )
}

/// The driver version as its vendor writes it (gfxstream's decoding; the driver's own text when it has digits).
pub fn driver_text(vendor_id: u32, packed: u32, info: &str) -> String {
    if info.chars().any(|c| c.is_ascii_digit()) {
        return info.trim().to_string();
    }
    match vendor_id {
        // NVIDIA: 10.8.8.6 bits.
        0x10DE => format!("{}.{}", packed >> 22, (packed >> 14) & 0xFF),
        0x8086 if cfg!(windows) => format!("{}.{}", packed >> 14, packed & 0x3FFF),
        _ => version_text(packed),
    }
}
