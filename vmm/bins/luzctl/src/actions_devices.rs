// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices …`: making, changing, starting and ending devices.

use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, LONG_CALL, device_done, done, failure};
use crate::actions_proxies::choose;
use crate::args::Command;
use crate::render;

const BOOT_WAIT: Duration = Duration::from_secs(300);

pub fn run(client: &Client, command: &Command) -> Result<Done, RpcError> {
    let call = |method: &str, params: Value| client.call(method, Some(params));
    Ok(match command {
        Command::DevicesList => {
            let list = client.call("devices.list", None)?;
            done(list.clone(), render::devices(&list))
        }
        Command::DevicesCreate {
            name,
            labels,
            config,
            proxy,
            plain,
        } => {
            let mut config = config.clone();
            if let Some(proxy) = proxy {
                choose(client, &mut config, proxy)?;
            }
            let mut params = json!({ "name": name, "labels": labels, "config": config });
            if *plain {
                params["prepared"] = json!(false);
            }
            // The copy of a prepared disk is gigabytes.
            device_done(client.call_with_timeout("devices.create", Some(params), LONG_CALL)?)
        }
        Command::DevicesEdit {
            device,
            changes,
            proxy,
        } => edit(client, device, changes, proxy.as_deref())?,
        Command::DevicesRm { device, force } => {
            let result = call(
                "devices.delete",
                json!({ "device": device, "force": force }),
            )?;
            done(result, format!("deleted {device}"))
        }
        Command::DevicesClone { device, name } => {
            let params = json!({ "device": device, "name": name });
            device_done(client.call_with_timeout("devices.clone", Some(params), LONG_CALL)?)
        }
        Command::DevicesStart { device, wait, cold } => start(client, device, *wait, *cold)?,
        Command::DevicesStop {
            device,
            force,
            timeout_ms,
        } => {
            let mut params = json!({ "device": device, "force": force });
            if let Some(timeout) = timeout_ms {
                params["timeout_ms"] = json!(timeout);
            }
            device_done(call("devices.stop", params)?)
        }
        Command::DevicesKill { device, force } => device_done(call(
            "devices.kill",
            json!({ "device": device, "force": force }),
        )?),
        _ => done(Value::Null, String::new()),
    })
}

fn edit(
    client: &Client,
    device: &str,
    changes: &Value,
    proxy: Option<&str>,
) -> Result<Done, RpcError> {
    let mut params = changes.clone();
    if let Some(proxy) = proxy {
        if params["config"].is_null() {
            let info = client.call("devices.get", Some(json!({ "device": device })))?;
            params["config"] = info["config"].clone();
        }
        choose(client, &mut params["config"], proxy)?;
    }
    params["device"] = json!(device);
    Ok(device_done(client.call("devices.update", Some(params))?))
}

/// Starts a device; with `wait`, returns once it runs (or failed to boot).
fn start(client: &Client, device: &str, wait: bool, cold: bool) -> Result<Done, RpcError> {
    let mut params = json!({ "device": device });
    if cold {
        params["cold"] = json!(true);
    }
    let started = client.call("devices.start", Some(params))?;
    if !wait {
        return Ok(device_done(started));
    }
    let id = started["id"].clone();
    let ended = client.wait_for(BOOT_WAIT, |event, params| {
        event == "device.state"
            && params["device"] == id
            && matches!(params["state"].as_str(), Some("running" | "stopped"))
    });
    let info = client.call("devices.get", Some(json!({ "device": id })))?;
    match ended {
        Some((_, params)) if params["state"] == "running" => Ok(device_done(info)),
        Some((_, params)) => Err(failure(
            "vm_state",
            params["error"]
                .as_str()
                .unwrap_or("the device stopped while booting"),
        )),
        None => Err(failure("timeout", "the device did not boot in 300 s")),
    }
}
