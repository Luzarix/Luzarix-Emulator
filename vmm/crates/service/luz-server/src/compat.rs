// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a session of an older minor version does not see (`docs/api.md`, "Versioning"): members a later minor added
//! are left out of its answers and events, so a client that rejects unknown members keeps working.

use serde_json::Value;

/// Members of `DeviceInfo` with the minor version that added them.
const DEVICE_MEMBERS: &[(&str, u32)] = &[
    ("health", 2),
    ("graphics", 4),
    ("prepared", 9),
    ("notices", 9),
    ("suspended", 9),
    ("restored", 9),
];
/// Members of `ImageInfo` with the minor version that added them.
const IMAGE_MEMBERS: &[(&str, u32)] = &[("prepared", 9), ("made_of", 9)];
/// Members of `LayerInfo` with the minor version that added them.
const LAYER_MEMBERS: &[(&str, u32)] = &[("recipe", 9)];
/// Members of `StateChange` (`device.state`) with the minor version that added them.
const STATE_MEMBERS: &[(&str, u32)] = &[("cause", 5), ("restart", 5)];
/// Members of `ServiceInfo` with the minor version that added them.
const SERVICE_MEMBERS: &[(&str, u32)] = &[("images_dir", 8), ("problems", 8)];
/// Members of `HostCheck` with the minor version that added them.
const HOST_MEMBERS: &[(&str, u32)] = &[("encoders", 9), ("limits", 9)];
/// Members of `StreamInfo` with the minor version that added them.
const STREAM_MEMBERS: &[(&str, u32)] = &[
    ("latency", 7),
    ("codec", 9),
    ("sound", 9),
    ("sound_error", 9),
];
/// Methods whose result is one `DeviceInfo`.
const DEVICE_RESULTS: &[&str] = &[
    "devices.get",
    "devices.create",
    "devices.update",
    "devices.clone",
    "devices.start",
    "devices.stop",
    "devices.kill",
    "devices.suspend",
    "snapshots.load",
];
/// Events whose payload is one `DeviceInfo`.
const DEVICE_EVENTS: &[&str] = &["device.added", "device.updated"];
/// Methods whose result is one `ImageInfo`.
const IMAGE_RESULTS: &[&str] = &[
    "images.info",
    "images.import",
    "images.pull",
    "images.prepare",
];
/// Events whose payload is one `ImageInfo`.
const IMAGE_EVENTS: &[&str] = &["image.added", "image.updated"];

/// Methods whose result is one `LayerInfo`.
const LAYER_RESULTS: &[&str] = &["layers.add", "layers.refresh", "layers.build"];

/// The minor of a `major.minor` version.
pub fn minor(version: &str) -> u32 {
    version
        .split('.')
        .nth(1)
        .and_then(|minor| minor.parse().ok())
        .unwrap_or(0)
}

/// Whether a session of `minor` sees the payload of every event as it is.
pub fn current(minor: u32) -> bool {
    DEVICE_MEMBERS
        .iter()
        .chain(STATE_MEMBERS)
        .chain(IMAGE_MEMBERS)
        .chain(LAYER_MEMBERS)
        .chain(STREAM_MEMBERS)
        .all(|(_, added)| minor >= *added)
}

/// The result of `method` as a session of `minor` knows it.
pub fn answer(method: &str, minor: u32, result: &mut Value) {
    match method {
        "devices.list" => each(result, "devices", |device| strip_device(device, minor)),
        "images.list" => each(result, "images", |image| {
            strip(image, minor, IMAGE_MEMBERS);
        }),
        "layers.list" => each(result, "layers", |layer| {
            strip(layer, minor, LAYER_MEMBERS);
        }),
        "stream.list" => each(result, "streams", |stream| {
            strip(stream, minor, STREAM_MEMBERS);
        }),
        "stream.start" => strip(result, minor, STREAM_MEMBERS),
        "service.info" => strip(result, minor, SERVICE_MEMBERS),
        "host.check" => strip(result, minor, HOST_MEMBERS),
        _ if DEVICE_RESULTS.contains(&method) => strip_device(result, minor),
        _ if IMAGE_RESULTS.contains(&method) => strip(result, minor, IMAGE_MEMBERS),
        _ if LAYER_RESULTS.contains(&method) => strip(result, minor, LAYER_MEMBERS),
        _ => {}
    }
}

/// Every entry of the list `name` of an answer.
fn each(result: &mut Value, name: &str, change: impl FnMut(&mut Value)) {
    if let Some(entries) = result[name].as_array_mut() {
        entries.iter_mut().for_each(change);
    }
}

/// Whether a session of `minor` does not know this event at all: a health issue of a later kind.
pub fn unknown(event: &str, minor: u32, payload: &Value) -> bool {
    minor < 9 && event == "device.health" && payload["issue"]["kind"] == "not_responding"
}

/// The payload of `event` as a session of `minor` knows it.
pub fn event(event: &str, minor: u32, payload: &mut Value) {
    if DEVICE_EVENTS.contains(&event) {
        strip_device(payload, minor);
    } else if IMAGE_EVENTS.contains(&event) {
        strip(payload, minor, IMAGE_MEMBERS);
    } else if event == "layer.added" {
        strip(payload, minor, LAYER_MEMBERS);
    } else if event == "device.state" {
        strip(payload, minor, STATE_MEMBERS);
        strip_later_causes(payload, minor);
    } else if event == "stream.state" {
        strip(payload, minor, STREAM_MEMBERS);
    }
}

/// A cause a session does not know is left out: the reason stays in `error`.
fn strip_later_causes(state: &mut Value, minor: u32) {
    let later = matches!(
        state["cause"].as_str(),
        Some("vm_failed" | "not_responding")
    );
    if minor < 9 && later {
        strip(state, minor, &[("cause", 9)]);
    }
}

fn strip_device(device: &mut Value, minor: u32) {
    strip(device, minor, DEVICE_MEMBERS);
    if minor < 9
        && let Some(issues) = device.get_mut("health").and_then(Value::as_array_mut)
    {
        issues.retain(|issue| issue["kind"] != "not_responding");
    }
}

fn strip(object: &mut Value, minor: u32, added_in: &[(&str, u32)]) {
    if let Some(members) = object.as_object_mut() {
        for (member, added) in added_in {
            if minor < *added {
                members.remove(*member);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn older_sessions_do_not_see_later_members() {
        let device = json!({ "id": "a", "health": [{ "kind": "anr" }] });
        let mut list = json!({ "devices": [device.clone()] });
        answer("devices.list", 1, &mut list);
        assert!(list["devices"][0].get("health").is_none());
        let mut one = device.clone();
        answer("devices.start", 2, &mut one);
        assert!(one.get("health").is_some());
        event("device.updated", 0, &mut one);
        assert!(one.get("health").is_none());
        let mut info =
            json!({ "server": "luzd/0.1.0", "images_dir": "D:/data/images", "problems": [] });
        answer("service.info", 8, &mut info);
        assert!(info.get("problems").is_some());
        answer("service.info", 7, &mut info);
        assert_eq!(info, json!({ "server": "luzd/0.1.0" }));
        assert_eq!((minor("1.2"), minor("1")), (2, 0));
        assert!(current(9) && !current(8) && !current(1));
        let image = json!({ "id": "img", "prepared": { "prepared_at_ms": 1, "size_bytes": 2 },
            "made_of": { "base": "ours" } });
        let mut images = json!({ "images": [image.clone()] });
        answer("images.list", 9, &mut images);
        assert!(images["images"][0].get("prepared").is_some());
        answer("images.list", 8, &mut images);
        assert_eq!(images, json!({ "images": [{ "id": "img" }] }));
        let mut added = image.clone();
        event("image.added", 8, &mut added);
        assert_eq!(added, json!({ "id": "img" }));
        let layer = json!({ "id": "mine", "recipe": { "removed": [], "setup": [] } });
        let mut layers = json!({ "layers": [layer.clone()] });
        answer("layers.list", 8, &mut layers);
        assert_eq!(layers, json!({ "layers": [{ "id": "mine" }] }));
        let mut added = layer.clone();
        event("layer.added", 9, &mut added);
        assert_eq!(added, layer);
        let mut state = json!({ "device": "a", "state": "stopped", "cause": "gpu_lost" });
        event("device.state", 4, &mut state);
        assert!(state.get("cause").is_none());
        let mut state = json!({ "device": "a", "cause": "vm_failed", "restart": { "of": 3 } });
        event("device.state", 8, &mut state);
        assert!(state.get("cause").is_none() && state.get("restart").is_some());
    }

    #[test]
    fn an_older_session_does_not_see_the_codec() {
        let stream = json!({ "id": "a", "codec": "h264", "sound": false, "latency": {} });
        let mut list = json!({ "streams": [stream.clone()] });
        answer("stream.list", 8, &mut list);
        assert_eq!(list, json!({ "streams": [{ "id": "a", "latency": {} }] }));
        let mut state = stream.clone();
        event("stream.state", 6, &mut state);
        assert_eq!(state, json!({ "id": "a" }));
        let mut check = json!({ "gpu": {}, "encoders": [] });
        answer("host.check", 8, &mut check);
        assert_eq!(check, json!({ "gpu": {} }));
    }
}
