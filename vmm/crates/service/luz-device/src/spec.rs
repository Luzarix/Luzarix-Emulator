// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device.json`: what the service passes to one runtime process (written by `luz-runner/src/spec.rs`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How the device draws (ADR 0018); `auto` is resolved to one of the others before crosvm starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Graphics {
    Auto,
    /// gfxstream on the host's Vulkan driver.
    Gpu,
    /// gfxstream on the host's SwiftShader.
    HostCpu,
    /// SwiftShader in the guest, 2D scanout.
    GuestCpu,
}

impl Graphics {
    /// The name in `device.json` and in logs.
    pub fn name(self) -> &'static str {
        match self {
            Graphics::Auto => "auto",
            Graphics::Gpu => "gpu",
            Graphics::HostCpu => "host-cpu",
            Graphics::GuestCpu => "guest-cpu",
        }
    }

    /// Whether the guest renders through gfxstream on the host.
    pub fn on_host(self) -> bool {
        matches!(self, Graphics::Gpu | Graphics::HostCpu)
    }
}

/// Where the device's sound goes (ADR 0036).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SoundPath {
    /// crosvm plays on the default speakers by itself: a runtime pack without patch 0016.
    #[default]
    Crosvm,
    /// Nowhere; the device has no microphone.
    Off,
    /// To this runtime (`luz-sound`), which has the volume and the recording.
    Runtime,
}

/// A place in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpecPlace {
    pub latitude: f64,
    pub longitude: f64,
}

/// One device run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceSpec {
    pub uuid: String,
    pub name: String,
    /// Per-device folder on a fast disk: OS disk, logs, state.
    pub device_dir: PathBuf,
    /// Unpacked image: kernel, vendor_ramdisk, generic_ramdisk, bootconfig.txt, cmdline.txt, img/.
    pub image_dir: PathBuf,
    /// crosvm of the runtime pack (Luzarix patches applied).
    pub crosvm: PathBuf,
    #[serde(default = "defaults::cpus")]
    pub cpus: u32,
    #[serde(default = "defaults::memory_mib")]
    pub memory_mib: u32,
    #[serde(default = "defaults::width")]
    pub width: u32,
    #[serde(default = "defaults::height")]
    pub height: u32,
    #[serde(default = "defaults::dpi")]
    pub dpi: u32,
    /// 30 (a 60 Hz display that renders half its frames), 60, 90 or 120 (ADR 0042).
    #[serde(default = "defaults::refresh_hz")]
    pub refresh_hz: u32,
    /// 127.0.0.1 port of the ADB bridge.
    #[serde(default = "defaults::adb_port")]
    pub adb_port: u16,
    #[serde(default = "defaults::userdata_mib")]
    pub userdata_mib: u64,
    /// crosvm display window (developer view).
    #[serde(default)]
    pub window: bool,
    /// Host ADB key the guest trusts (written after the boot).
    #[serde(default)]
    pub adb_public_key: String,
    #[serde(default)]
    pub extra_boot: BTreeMap<String, String>,
    /// `{mode, mobile?, proxy?}` (the network choice of `luz-signals`); `proxy` is `listed` when the service gives the
    /// address in another way (ADR 0049).
    #[serde(default)]
    pub network: Value,
    /// IANA name, `computer` for the time zone of this computer, or none: Android keeps its own (ADR 0053).
    #[serde(default)]
    pub time_zone: Option<String>,
    /// Near it a device is that was nowhere yet.
    #[serde(default)]
    pub place: Option<SpecPlace>,
    /// Variant of the image's brand set; empty: random once (`wallpaper`).
    #[serde(default)]
    pub wallpaper: String,
    /// The display never goes dark: devices shown in a window.
    #[serde(default)]
    pub keep_screen_on: bool,
    /// Android's keyguard; `false` enables the image's no-lock-screen overlay.
    #[serde(default = "defaults::yes")]
    pub lock_screen: bool,
    /// Optional apps of the image this device has (ADR 0051).
    #[serde(default)]
    pub apps: Vec<String>,
    /// Read-only layer disks (erofs) after the OS disk.
    #[serde(default)]
    pub layers: Vec<PathBuf>,
    #[serde(default = "defaults::graphics")]
    pub graphics: Graphics,
    /// The service's cache folder (GPU checks); the device folder's parent without it.
    #[serde(default)]
    pub cache_dir: Option<PathBuf>,
    /// The Vulkan device gfxstream renders on; set by the graphics choice.
    #[serde(default)]
    pub gpu_index: Option<u32>,
    /// The lowest power mode of the device while nobody uses it (ADR 0022, 0030).
    #[serde(default = "defaults::power_mode")]
    pub power_mode: String,
    /// `adb root` and `su` work in Android (ADR 0030).
    #[serde(default = "defaults::yes")]
    pub root: bool,
    /// Memory Android frees goes back to the host (crosvm patch 0015).
    #[serde(default)]
    pub return_memory: bool,
    /// Where the sound goes.
    #[serde(default)]
    pub sound: SoundPath,
    /// The image's cameras take their pictures from this runtime (its feature `camera_source`, ADR 0038).
    #[serde(default)]
    pub camera: bool,
    /// The image has the agent of this project; one made of a user's system image may not (ADR 0047).
    #[serde(default = "defaults::yes")]
    pub agent: bool,
    /// Videos of the device's apps are decoded by this computer (the image's feature `video_decoding`, ADR 0041).
    #[serde(default)]
    pub video_decoding: bool,
    /// The board has a gamepad (ADR 0042; the runtime pack's feature `input_from_file`).
    #[serde(default)]
    pub gamepad: bool,
    /// The runtime pack can save the running Android and go on from it (its feature `snapshots`, ADR 0040).
    #[serde(default)]
    pub snapshots: bool,
    /// A state the device was suspended with is dropped, not used: the start is an ordinary boot.
    #[serde(default)]
    pub cold: bool,
    /// Set by the run: `luz-net` takes the frames (ADR 0024).
    #[serde(default)]
    pub own_network: bool,
    /// Set by the run: the saved state this start goes on from.
    #[serde(default)]
    pub resume_from: Option<PathBuf>,
}

mod defaults {
    use super::Graphics;

    pub fn cpus() -> u32 {
        2
    }
    pub fn memory_mib() -> u32 {
        2048
    }
    pub fn width() -> u32 {
        720
    }
    pub fn height() -> u32 {
        1280
    }
    pub fn dpi() -> u32 {
        320
    }
    pub fn refresh_hz() -> u32 {
        60
    }
    pub fn adb_port() -> u16 {
        6520
    }
    pub fn userdata_mib() -> u64 {
        6144
    }
    pub fn yes() -> bool {
        true
    }
    pub fn graphics() -> Graphics {
        Graphics::GuestCpu
    }
    pub fn power_mode() -> String {
        "performance".into()
    }
}

impl DeviceSpec {
    /// Reads `device.json`.
    pub fn load(path: &Path) -> Result<DeviceSpec, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Prefix of the device's channel pipes (`luzarix-<uuid>`).
    pub fn pipe_prefix(&self) -> String {
        format!("luzarix-{}", self.uuid)
    }

    /// The LVMP endpoint.
    pub fn lvmp_pipe(&self) -> String {
        format!(r"\\.\pipe\luzarix-vm-{}", self.uuid)
    }

    /// Base name of the display frame rings (`docs/frames.md`): scanout n is `<base>-<n>`.
    pub fn frame_ring(&self) -> String {
        format!(r"Local\luzarix-frames-{}", self.uuid)
    }

    /// The pipe crosvm's slirp process relays the device's frames to when `luz-net` runs (ADR 0024).
    pub fn net_pipe(&self) -> String {
        format!(r"\\.\pipe\luzarix-net-{}", self.uuid)
    }

    /// crosvm's control pipe, there on a device whose running state can be saved.
    pub fn control_pipe(&self) -> Option<String> {
        self.saves_memory().then(|| self.pipe("control"))
    }

    /// Whether the running Android can be saved (ADR 0040): what the graphics card holds of it cannot.
    pub fn saves_memory(&self) -> bool {
        self.snapshots && self.graphics == Graphics::GuestCpu
    }

    /// The pipe of what Android plays; `<pipe>-in` is the one of what its apps record.
    pub fn sound_pipe(&self) -> String {
        self.pipe("sound")
    }

    /// The pipe of one board channel (`hvc6`, `touch`, `ttyS0`, ...).
    pub fn pipe(&self, name: &str) -> String {
        format!(r"\\.\pipe\{}-{name}", self.pipe_prefix())
    }

    /// The refresh rate of the display's mode.
    pub fn display_hz(&self) -> u32 {
        self.refresh_hz.max(60)
    }

    /// A file of the device folder.
    pub fn file(&self, name: &str) -> PathBuf {
        self.device_dir.join(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_service_writes_with_defaults() {
        let spec: DeviceSpec = serde_json::from_str(
            r#"{"uuid":"u1","name":"Phone","device_dir":"D:/d","image_dir":"D:/i","crosvm":"C:/c/crosvm.exe",
                "cpus":4,"adb_port":7100,"graphics":"host-cpu","network":{"mode":"wifi"},"extra_boot":{"a":"1"}}"#,
        )
        .expect("spec");
        assert_eq!(spec.cpus, 4);
        assert_eq!(spec.memory_mib, 2048);
        assert_eq!(spec.graphics, Graphics::HostCpu);
        assert!(spec.lock_screen && spec.root && spec.agent);
        assert_eq!(spec.power_mode, "performance");
        assert_eq!(spec.pipe("ttyS0"), r"\\.\pipe\luzarix-u1-ttyS0");
        assert_eq!(spec.lvmp_pipe(), r"\\.\pipe\luzarix-vm-u1");
        assert_eq!(spec.frame_ring(), r"Local\luzarix-frames-u1");
        assert!(serde_json::from_str::<DeviceSpec>(r#"{"uuid":"u"}"#).is_err());
    }
}
