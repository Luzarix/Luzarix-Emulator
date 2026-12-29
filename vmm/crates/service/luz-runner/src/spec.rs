// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device.json` of the runtime (its `DeviceSpec`), written from a device's `luz-config`.

use std::path::Path;

use luz_config::config::{DeviceConfig, GpuMode, PowerMode};
use luz_config::network::NetworkConfig;
use luz_library::images;
use luz_library::records::DeviceRecord;
use luz_library::runtimes::has_feature;
use serde_json::{Map, Value, json};

/// The runtime's specification of `record` booting the image in `image_dir` with the runtime pack of `crosvm`.
pub fn device_spec(
    record: &DeviceRecord,
    device_dir: &Path,
    image_dir: &Path,
    crosvm: &Path,
    adb_public_key: &str,
) -> Value {
    let config = &record.config;
    let display = config.display.as_ref();
    let keep_on = display.and_then(|d| d.keep_on).unwrap_or(false);
    // What the configuration leaves out is the profile's.
    let given = config.profile.defaults();
    json!({
        "uuid": record.id,
        "name": record.name,
        "device_dir": device_dir,
        "image_dir": image_dir,
        "crosvm": crosvm,
        "cpus": config.cpu.as_ref().and_then(|c| c.count).unwrap_or(given.cpu_count),
        "memory_mib": config.memory.as_ref().and_then(|m| m.size_mib).unwrap_or(given.memory_mib),
        "width": display.and_then(|d| d.width).unwrap_or(given.width),
        "height": display.and_then(|d| d.height).unwrap_or(given.height),
        "dpi": display.and_then(|d| d.dpi).unwrap_or(given.dpi),
        "refresh_hz": display.and_then(|d| d.refresh_hz).unwrap_or(given.refresh_hz),
        "userdata_mib": userdata_mib(config),
        "adb_port": record.adb_port,
        "adb_public_key": adb_public_key,
        "extra_boot": config.boot_properties,
        "network": network(config),
        "apps": config.apps,
        "wallpaper": config.wallpaper.clone().unwrap_or_default(),
        // A device shown in a window: the picture never goes dark and Android opens unlocked (ADR 0007, 0008).
        "keep_screen_on": keep_on,
        "lock_screen": !keep_on,
        "graphics": graphics(config),
        "power_mode": power_mode(config),
        "root": config.root.unwrap_or(true),
        "return_memory": returns_memory(config) && pack_has(crosvm, "memory_return"),
        "sound": sound(config, crosvm),
        "camera": images::has_feature(image_dir, "camera_source"),
        "agent": !images::lacks_agent(image_dir),
        "video_decoding": decodes_videos(config) && images::has_feature(image_dir, "video_decoding"),
        "gamepad": has_gamepad(config) && pack_has(crosvm, "input_from_file"),
        "snapshots": pack_has(crosvm, "snapshots"),
    })
}

/// `luz-config` `devices.balloon` (profile default when absent): memory Android frees goes back to the host.
fn returns_memory(config: &DeviceConfig) -> bool {
    let devices = config.devices.as_ref();
    devices
        .and_then(|devices| devices.balloon)
        .unwrap_or(config.profile.defaults().devices.balloon)
}

/// `luz-config` `devices.video_decoding` (profile default when absent): this computer decodes the videos of apps.
fn decodes_videos(config: &DeviceConfig) -> bool {
    let devices = config.devices.as_ref();
    devices
        .and_then(|devices| devices.video_decoding)
        .unwrap_or(config.profile.defaults().devices.video_decoding)
}

/// `luz-config` `devices.gamepad` (profile default when absent): the board has a gamepad (ADR 0042).
fn has_gamepad(config: &DeviceConfig) -> bool {
    let devices = config.devices.as_ref();
    devices
        .and_then(|devices| devices.gamepad)
        .unwrap_or(config.profile.defaults().devices.gamepad)
}

/// `luz-config` `devices.sound` (profile default when absent) as the runtime's `SoundPath` (ADR 0036).
fn sound(config: &DeviceConfig, crosvm: &Path) -> &'static str {
    let devices = config.devices.as_ref();
    let wanted = devices
        .and_then(|devices| devices.sound)
        .unwrap_or(config.profile.defaults().devices.sound);
    match (pack_has(crosvm, "host_sound"), wanted) {
        // Its crosvm cannot be told: it plays on the default speakers whatever the configuration says.
        (false, _) => "crosvm",
        (true, true) => "runtime",
        (true, false) => "off",
    }
}

/// Whether the runtime pack of `crosvm` has `feature` (`runtime.features` of its `pack.json`). Without `memory_return`
/// a device keeps its memory: that crosvm ends when a guest reports free pages.
fn pack_has(crosvm: &Path, feature: &str) -> bool {
    crosvm
        .parent()
        .is_some_and(|folder| has_feature(folder, feature))
}

/// The size of the device's user data partition, fixed when its disk is made.
pub fn userdata_mib(config: &DeviceConfig) -> u32 {
    let disks = config.disks.as_ref();
    disks
        .and_then(|disks| disks.userdata_size_mib)
        .unwrap_or(config.profile.defaults().userdata_mib)
}

/// `luz-config` `power_mode` (profile default when absent): the lowest power mode of the device while nobody
/// uses it: its render rate (ADR 0022) and its share of the host's processor (ADR 0030).
fn power_mode(config: &DeviceConfig) -> &'static str {
    match config
        .power_mode
        .unwrap_or(config.profile.defaults().power_mode)
    {
        PowerMode::Performance => "performance",
        PowerMode::Balanced => "balanced",
        PowerMode::Eco => "eco",
    }
}

/// `luz-config` `gpu.mode` (profile default when absent) as the runtime's graphics mode; `auto` is resolved by the
/// runtime next to crosvm, which also falls back to `guest-cpu` when the GPU path cannot start.
fn graphics(config: &DeviceConfig) -> &'static str {
    let mode = config
        .gpu
        .as_ref()
        .and_then(|gpu| gpu.mode)
        .unwrap_or(config.profile.defaults().gpu);
    match mode {
        GpuMode::Auto => "auto",
        GpuMode::Gpu => "gpu",
        GpuMode::HostCpu => "host-cpu",
        GpuMode::GuestCpu => "guest-cpu",
    }
}

/// The variable of `luzvm`'s environment with the address of a proxy of the list: `device.json` would keep its password
/// on the disk (ADR 0049).
pub const PROXY_ENV: &str = "LUZVM_PROXY";
/// The proxy of such a device in `device.json`. It is no address: a runtime that does not take the address from its
/// environment cannot start the device, where leaving the proxy out would let it go out directly.
pub const LISTED: &str = "listed";

/// `luz-config` `network` as the runtime's `{mode, mobile: {country, operator, rat, number}, proxy?}` (the proxy URL as
/// given; the runtime passes it to its own network stack, ADR 0024).
fn network(config: &DeviceConfig) -> Value {
    let mut value = network_mode(config);
    let named = config.network.as_ref();
    if named.and_then(NetworkConfig::proxy_id).is_some() {
        value["proxy"] = json!(LISTED);
    } else if let Some(proxy) = named.and_then(NetworkConfig::proxy) {
        value["proxy"] = json!(proxy.0);
    }
    value
}

fn network_mode(config: &DeviceConfig) -> Value {
    match &config.network {
        None | Some(NetworkConfig::Wifi { .. }) => json!({ "mode": "wifi" }),
        Some(NetworkConfig::Disconnected) => json!({ "mode": "none" }),
        Some(NetworkConfig::Mobile {
            country,
            operator,
            generation,
            number,
            ..
        }) => {
            let mut mobile = Map::new();
            mobile.insert("country".into(), json!(country));
            if let Some(operator) = operator {
                mobile.insert("operator".into(), json!(operator));
            }
            if let Some(generation) = generation {
                mobile.insert(
                    "rat".into(),
                    serde_json::to_value(generation).unwrap_or(Value::Null),
                );
            }
            if let Some(number) = number {
                mobile.insert("number".into(), json!(number));
            }
            json!({ "mode": "mobile", "mobile": mobile })
        }
    }
}

/// The own network stack of the runtime pack, next to crosvm (ADR 0024).
pub const NETSTACK_EXE: &str = "luz-net.exe";

/// Whether the runtime pack of `crosvm` has the own network stack.
pub fn has_netstack(crosvm: &Path) -> bool {
    crosvm
        .parent()
        .is_some_and(|folder| folder.join(NETSTACK_EXE).is_file())
}

/// Whether the configuration asks for something the runtime of `crosvm` cannot do (an upstream proxy needs the
/// own network stack, ADR 0024).
pub fn unsupported_member(config: &DeviceConfig, crosvm: &Path) -> Option<&'static str> {
    let network = config.network.as_ref()?;
    if has_netstack(crosvm) {
        return None;
    }
    let listed = network.proxy_id().map(|_| "network.proxy_id");
    listed.or_else(|| network.proxy().map(|_| "network.proxy"))
}

#[cfg(test)]
mod tests;
