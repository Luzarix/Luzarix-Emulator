// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device <device> …`: input, screenshots, health, apps and files, and any device method of a running device.

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, device_done, done, failure};
use crate::actions_transfer::{self, Kind};
use crate::args::DeviceAction;
use crate::render;
use crate::screenshot;

pub fn run(
    client: &Client,
    device: &str,
    action: &DeviceAction,
    json: bool,
) -> Result<Done, RpcError> {
    let send =
        |kind, files: &[String]| actions_transfer::command(client, device, kind, files, json);
    let lvmp = |method: &str, params: Option<Value>| {
        let mut call = json!({ "device": device, "method": method });
        if let Some(params) = params {
            call["params"] = params;
        }
        client.call("device.call", Some(call))
    };
    let ok = |result: Value| done(result, "ok".into());
    Ok(match action {
        DeviceAction::Info => {
            device_done(client.call("devices.get", Some(json!({ "device": device })))?)
        }
        DeviceAction::Tap { x, y } => ok(lvmp("input.touch", Some(touch(&[(*x, *y)])))?),
        DeviceAction::Swipe { from, to } => {
            let points: Vec<(u32, u32)> = (0..=10)
                .map(|step| (lerp(from.0, to.0, step), lerp(from.1, to.1, step)))
                .collect();
            ok(lvmp("input.touch", Some(touch(&points)))?)
        }
        DeviceAction::Text(text) => ok(lvmp("input.text", Some(json!({ "text": text })))?),
        DeviceAction::Key(key) => ok(lvmp(
            "input.key",
            Some(json!({ "key": key, "action": "press" })),
        )?),
        DeviceAction::Screenshot(path) => {
            let ring = lvmp("display.frames", Some(json!({ "index": 0 })))?;
            let name = ring["name"].as_str().unwrap_or_default();
            let (width, height) =
                screenshot::save(name, path).map_err(|e| failure("resource", &e))?;
            let json = json!({ "path": path, "width": width, "height": height });
            done(json, format!("saved {} ({width}x{height})", path.display()))
        }
        DeviceAction::Install(files) => send(Kind::Install, files)?,
        DeviceAction::Put(files) => send(Kind::Put, files)?,
        DeviceAction::Diagnose(wanted) => crate::actions_diagnose::run(client, device, wanted)?,
        DeviceAction::Health => {
            let report = lvmp("vm.health", None)?;
            let text = render::health(&report);
            done(report, text)
        }
        DeviceAction::Call { method, params } => {
            let result = lvmp(method, params.clone())?;
            let text = serde_json::to_string_pretty(&result).unwrap_or_default();
            done(result, text)
        }
    })
}

/// A press at the first point, moves through the others, a release at the last.
fn touch(points: &[(u32, u32)]) -> Value {
    let mut events = Vec::new();
    for (index, (x, y)) in points.iter().enumerate() {
        let action = if index == 0 { "down" } else { "move" };
        events.push(json!({ "action": action, "pointer": 0, "x": x, "y": y }));
    }
    if let Some((x, y)) = points.last() {
        events.push(json!({ "action": "up", "pointer": 0, "x": x, "y": y }));
    }
    json!({ "events": events })
}

fn lerp(a: u32, b: u32, step: u32) -> u32 {
    (i64::from(a) + (i64::from(b) - i64::from(a)) * i64::from(step) / 10) as u32
}
