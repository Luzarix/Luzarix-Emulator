// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service's devices and images in the shapes the interface uses (`src/shared/lib/ipc.ts`), and a new
//! device's draft as a `luz-config` document.

use luz_api::types::devices::{
    DeviceInfo, DeviceNotice, DeviceState, HealthIssue, Restart, StopCause, VmGraphics, VmRestored,
};
use luz_api::types::images::ImageInfo;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::service::network::{network_config, network_view};

/// Hardware of a device; what the interface edits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub cpus: u32,
    pub memory_mib: u32,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub userdata_mib: u32,
}

/// A new device's hardware: what is left out, the service decides for this computer (ADR 0046).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DraftHardware {
    #[serde(default)]
    pub cpus: Option<u32>,
    #[serde(default)]
    pub memory_mib: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
}

/// What the interface sends to create a device.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceDraft {
    pub name: String,
    pub image: String,
    pub profile: DraftHardware,
    pub network: Value,
    /// Layers of the device (ADR 0012): the user's Google services package, when chosen.
    #[serde(default)]
    pub layers: Vec<String>,
    /// `luz-config` 1.3 `gpu.mode`: `auto` (absent), `gpu`, `host-cpu`, `guest-cpu`.
    #[serde(default)]
    pub graphics: Option<String>,
    /// `false`: the plain image even when it is prepared (lea/1 1.9); absent: the service's default.
    #[serde(default)]
    pub prepared: Option<bool>,
    /// `luz-config` `profile` the user chose; absent: the manager's usual one.
    #[serde(default)]
    pub usage: Option<String>,
    #[serde(default)]
    pub power_mode: Option<String>,
    /// `false`: `adb root` and `su` give nothing (`luz-config` 1.4).
    #[serde(default)]
    pub root: Option<bool>,
    /// Optional apps of the image (`luz-config` 1.4, ADR 0051).
    #[serde(default)]
    pub apps: Vec<String>,
    /// IANA name (`luz-config` 1.4, ADR 0053); absent: that of the place the device goes online from.
    #[serde(default)]
    pub time_zone: Option<String>,
}

/// A device's live state as the interface hears it (`device-state`).
#[derive(Debug, Clone, Serialize)]
pub struct StateReport {
    pub id: String,
    pub state: DeviceState,
    pub boot_ms: Option<u64>,
    pub error: Option<String>,
    pub progress: Option<Progress>,
    /// With `stopped`: the device ended on its own for a known cause (ADR 0021, ADR 0046).
    pub cause: Option<StopCause>,
    /// With `starting`: the service started it again on its own after such an end.
    pub restart: Option<Restart>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub stage: String,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub image: String,
    /// Unix seconds.
    pub created_at: u64,
    pub profile: Profile,
    pub network: Value,
    pub wallpaper: String,
    pub adb_port: u16,
    /// The program that created it (`luzarix-manager`, `luzctl`, `luzarix-engine`).
    pub creator: String,
    pub started_by: Option<String>,
    pub status: StateReport,
    pub image_found: bool,
    /// Its layers (ADR 0012); the interface marks a device with Google services.
    pub layers: Vec<String>,
    /// Trouble inside Android since its start (ADR 0014), the newest first.
    pub health: Vec<HealthIssue>,
    /// How the running (or last) instance draws (ADR 0018).
    pub graphics: Option<VmGraphics>,
    /// Made from its image's prepared disk (ADR 0029).
    pub prepared: bool,
    /// Off, and the next start goes on where it was (ADR 0040).
    pub suspended: bool,
    /// What the running instance made of a saved state it found.
    pub restored: Option<VmRestored>,
    /// Things about the running instance that are no error (ADR 0046).
    pub notices: Vec<DeviceNotice>,
}

/// The device as the interface shows it; a size the configuration leaves out is its profile's, as the service runs it.
pub fn device_view(info: DeviceInfo, images: &[ImageInfo]) -> DeviceView {
    let config = &info.config;
    let display = config.display.as_ref();
    let given = config.profile.defaults();
    let profile = Profile {
        cpus: u32::from(config.cpu.as_ref().and_then(|c| c.count).unwrap_or(given.cpu_count)),
        memory_mib: config.memory.as_ref().and_then(|m| m.size_mib).unwrap_or(given.memory_mib),
        width: display.and_then(|d| d.width).unwrap_or(given.width),
        height: display.and_then(|d| d.height).unwrap_or(given.height),
        dpi: u32::from(display.and_then(|d| d.dpi).unwrap_or(given.dpi)),
        userdata_mib: config.disks.as_ref().and_then(|d| d.userdata_size_mib).unwrap_or(given.userdata_mib),
    };
    let status = StateReport {
        id: info.id.clone(),
        state: info.state,
        boot_ms: info.boot_ms,
        error: info.error.clone(),
        progress: info.progress.as_ref().map(|p| Progress { stage: p.stage.clone(), percent: p.percent }),
        cause: None,
        restart: None,
    };
    DeviceView {
        health: info.health.clone(),
        graphics: info.graphics.clone(),
        prepared: info.prepared,
        notices: info.notices.clone(),
        suspended: info.suspended,
        restored: info.restored.clone(),
        image_found: images.iter().any(|image| image.id == config.image.id),
        layers: config.layers.clone(),
        image: config.image.id.clone(),
        created_at: info.created_at_ms / 1000,
        network: network_view(config.network.as_ref()),
        wallpaper: config.wallpaper.clone().unwrap_or_default(),
        adb_port: info.adb_port,
        creator: info.creator.clone(),
        started_by: info.started_by.clone(),
        name: info.name.0.clone(),
        id: info.id,
        profile,
        status,
    }
}

/// `devices.create` params for a draft: the device is shown in a window, so its screen is kept on.
pub fn create_params(draft: &DeviceDraft) -> Value {
    let profile = &draft.profile;
    let mut params = json!({
        "name": draft.name.trim(),
        "config": {
            "luz_config": "1.1",
            "profile": draft.usage.as_deref().unwrap_or("testing"),
            "image": { "id": draft.image },
            "display": { "width": profile.width, "height": profile.height, "dpi": profile.dpi, "keep_on": true },
            "network": network_config(&draft.network),
        },
    });
    // Only what the person chose: otherwise the service's size for this computer applies (ADR 0046).
    if let Some(cpus) = profile.cpus {
        params["config"]["cpu"] = json!({ "count": cpus });
    }
    if let Some(memory) = profile.memory_mib {
        params["config"]["memory"] = json!({ "size_mib": memory });
    }
    // Only the refusal is sent: a service before 1.9 does not know the member.
    if draft.prepared == Some(false) {
        params["prepared"] = json!(false);
    }
    if !draft.layers.is_empty() {
        params["config"]["luz_config"] = json!("1.2");
        params["config"]["layers"] = json!(draft.layers);
    }
    // `auto` is the profile's default: only another choice is written (luz-config 1.3).
    if let Some(mode) = draft.graphics.as_deref().filter(|mode| *mode != "auto") {
        params["config"]["luz_config"] = json!("1.3");
        params["config"]["gpu"] = json!({ "mode": mode });
    }
    if let Some(mode) = &draft.power_mode {
        params["config"]["power_mode"] = json!(mode);
    }
    // Root is on unless switched off: `true` is never written.
    if draft.root == Some(false) {
        params["config"]["luz_config"] = json!("1.4");
        params["config"]["root"] = json!(false);
    }
    if !draft.apps.is_empty() {
        params["config"]["luz_config"] = json!("1.4");
        params["config"]["apps"] = json!(draft.apps);
    }
    if let Some(zone) = &draft.time_zone {
        params["config"]["luz_config"] = json!("1.4");
        params["config"]["time_zone"] = json!(zone);
    }
    // A proxy of the service's list (ADR 0049).
    if params["config"]["network"].get("proxy_id").is_some() {
        params["config"]["luz_config"] = json!("1.4");
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_becomes_a_config_and_back() {
        let draft = DeviceDraft {
            name: " Phone 1 ".into(),
            image: "android-17-x86_64-luz".into(),
            profile: DraftHardware { cpus: Some(4), memory_mib: Some(4096), width: 1080, height: 2400, dpi: 420 },
            network: json!({ "mode": "mobile", "country": "DE", "operator": "", "generation": "5g" }),
            layers: Vec::new(),
            graphics: None,
            prepared: None,
            usage: None,
            power_mode: None,
            root: None,
            apps: Vec::new(),
            time_zone: None,
        };
        let params = create_params(&draft);
        assert!(params["config"].get("apps").is_none());
        let with_apps = create_params(&DeviceDraft { apps: vec!["clock".into()], ..draft.clone() });
        assert_eq!((&with_apps["config"]["apps"], &with_apps["config"]["luz_config"]), (&json!(["clock"]), &json!("1.4")));
        assert!(params["config"].get("time_zone").is_none());
        let elsewhere = create_params(&DeviceDraft { time_zone: Some("Asia/Tokyo".into()), ..draft.clone() });
        assert_eq!((&elsewhere["config"]["time_zone"], &elsewhere["config"]["luz_config"]), (&json!("Asia/Tokyo"), &json!("1.4")));
        assert_eq!(params["name"], "Phone 1");
        assert_eq!(params["config"]["luz_config"], "1.1");
        let network = json!({ "mode": "wifi", "proxy_id": "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35" });
        let through = create_params(&DeviceDraft { network: network.clone(), ..draft.clone() });
        assert_eq!((&through["config"]["network"], &through["config"]["luz_config"]), (&network, &json!("1.4")));
        let with_layer = create_params(&DeviceDraft { layers: vec!["google-services".into()], ..draft.clone() });
        assert_eq!(with_layer["config"]["luz_config"], "1.2");
        assert_eq!(with_layer["config"]["layers"], json!(["google-services"]));
        assert!(params["config"].get("gpu").is_none());
        assert!(params.get("prepared").is_none());
        let plain = create_params(&DeviceDraft { prepared: Some(false), ..draft.clone() });
        assert_eq!(plain["prepared"], json!(false));
        let on_cpu = create_params(&DeviceDraft { graphics: Some("guest-cpu".into()), ..draft.clone() });
        assert_eq!(
            (&on_cpu["config"]["luz_config"], &on_cpu["config"]["gpu"]),
            (&json!("1.3"), &json!({ "mode": "guest-cpu" }))
        );
        assert!(params["config"].get("root").is_none() && params["config"].get("power_mode").is_none());
        let chosen = DeviceDraft {
            usage: Some("automation".into()),
            power_mode: Some("eco".into()),
            root: Some(false),
            ..draft.clone()
        };
        let config = create_params(&chosen)["config"].take();
        assert_eq!(
            (&config["profile"], &config["power_mode"], &config["root"], &config["luz_config"]),
            (&json!("automation"), &json!("eco"), &json!(false), &json!("1.4"))
        );
        let kept = DeviceDraft { root: Some(true), ..draft.clone() };
        assert!(create_params(&kept)["config"].get("root").is_none());
        assert_eq!(params["config"]["network"], json!({ "mode": "mobile", "country": "DE", "generation": "5g" }));
        assert_eq!(params["config"]["cpu"], json!({ "count": 4 }));
        assert_eq!(params["config"]["memory"], json!({ "size_mib": 4096 }));
        assert!(params["config"].get("disks").is_none());
        let untouched = DraftHardware { cpus: None, memory_mib: None, ..draft.profile.clone() };
        let config = create_params(&DeviceDraft { profile: untouched, ..draft.clone() })["config"].take();
        assert!(config.get("cpu").is_none() && config.get("memory").is_none() && config.get("disks").is_none());
        let info = json!({ "id": "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35", "name": "Phone 1", "creator": "luzarix-manager",
            "created_at_ms": 5000, "config": params["config"], "state": "stopped", "adb_port": 7100 });
        let view = device_view(serde_json::from_value(info).unwrap(), &[]);
        let chosen = Profile { cpus: 4, memory_mib: 4096, width: 1080, height: 2400, dpi: 420, userdata_mib: 16384 };
        assert_eq!(view.profile, chosen, "the data size is the profile's");
        assert_eq!(view.network["generation"], "5g");
        assert_eq!(view.created_at, 5);
        assert!(!view.image_found);
    }
}
