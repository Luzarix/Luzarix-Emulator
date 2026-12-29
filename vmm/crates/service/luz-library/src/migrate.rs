// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The Emulator Manager's device files (`manager.json`, before the manager became a client) as records.

use std::fs;
use std::path::Path;

use luz_config::config::DeviceConfig;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::records::DeviceRecord;

const MANAGER_FILE: &str = "manager.json";
const MANAGER: &str = "luzarix-manager";

#[derive(Deserialize)]
struct ManagerRecord {
    id: String,
    name: String,
    image: String,
    /// Unix seconds.
    created_at: u64,
    profile: ManagerProfile,
    network: Value,
    #[serde(default)]
    wallpaper: String,
    adb_port: u16,
}

#[derive(Deserialize)]
struct ManagerProfile {
    cpus: u32,
    memory_mib: u32,
    width: u32,
    height: u32,
    dpi: u32,
    userdata_mib: u32,
}

/// The record of a device folder that has only `manager.json`.
pub(crate) fn from_manager(folder: &Path) -> Option<DeviceRecord> {
    let text = fs::read_to_string(folder.join(MANAGER_FILE)).ok()?;
    let old: ManagerRecord = serde_json::from_str(&text).ok()?;
    let mut config = json!({
        "luz_config": "1.1",
        "profile": "testing",
        "image": { "id": old.image },
        "cpu": { "count": old.profile.cpus },
        "memory": { "size_mib": old.profile.memory_mib },
        // The manager showed every device in a window: never dark, no lock screen (ADR 0007, 0008).
        "display": { "width": old.profile.width, "height": old.profile.height, "dpi": old.profile.dpi, "keep_on": true },
        "disks": { "userdata_size_mib": old.profile.userdata_mib },
        "network": network(&old.network),
    });
    if !old.wallpaper.is_empty() {
        config["wallpaper"] = json!(old.wallpaper);
    }
    let config: DeviceConfig = serde_json::from_value(config).ok()?;
    Some(DeviceRecord {
        id: old.id,
        name: old.name,
        labels: Default::default(),
        creator: MANAGER.into(),
        created_at_ms: old.created_at.saturating_mul(1000),
        config,
        adb_port: old.adb_port,
        prepared: false,
    })
}

/// The manager's `{mode, country, operator, generation}` as `luz-config` `network`.
fn network(old: &Value) -> Value {
    let mode = old["mode"].as_str().unwrap_or("wifi");
    if mode != "mobile" {
        return json!({ "mode": if mode == "none" { "none" } else { "wifi" } });
    }
    let mut out = Map::new();
    out.insert("mode".into(), json!("mobile"));
    out.insert("country".into(), old["country"].clone());
    for key in ["operator", "generation"] {
        if old[key].as_str().is_some_and(|value| !value.is_empty()) {
            out.insert(key.into(), old[key].clone());
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use luz_config::network::NetworkConfig;

    #[test]
    fn a_manager_device_becomes_a_record() {
        let folder =
            std::env::temp_dir().join(format!("luz-library-migrate-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let text = r#"{"id":"b24e2774-8984-4c98-aa7d-44725bcabf56","name":"Phone 2","image":"android-17-x86_64-16968706-luz17",
            "created_at":1796214638,"profile":{"cpus":2,"memory_mib":2048,"width":720,"height":1280,"dpi":320,
            "userdata_mib":6144},"network":{"mode":"mobile","country":"DE","operator":"","generation":"4g"},
            "wallpaper":"horizon","adb_port":7101}"#;
        fs::write(folder.join(MANAGER_FILE), text).unwrap();
        let record = from_manager(&folder).unwrap();
        assert_eq!(record.creator, MANAGER);
        assert_eq!(record.adb_port, 7101);
        assert_eq!(record.created_at_ms, 1_796_214_638_000);
        assert_eq!(record.config.wallpaper.as_deref(), Some("horizon"));
        assert_eq!(
            record.config.display.as_ref().and_then(|d| d.keep_on),
            Some(true)
        );
        assert!(matches!(
            record.config.network,
            Some(NetworkConfig::Mobile { ref operator, .. }) if operator.is_none()
        ));
        fs::remove_dir_all(folder).ok();
    }
}
