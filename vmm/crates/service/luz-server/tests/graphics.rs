// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! How a device draws and the host check (ADR 0018), end to end with the fake runtime.
#![cfg(windows)]

mod common;

use common::{WAIT, config, service};
use luz_api_client::Client;
use serde_json::json;

#[test]
fn a_fallback_reaches_clients_and_stays_with_the_device() {
    let setup = service("graphics");
    let cli = Client::connect_to(&setup.endpoint, "luzctl/0.1.0", &["device.graphics"], WAIT)
        .expect("client");
    cli.call(
        "devices.create",
        Some(json!({ "name": "Phone", "config": config() })),
    )
    .unwrap();
    cli.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    let (_, event) = cli
        .wait_for(WAIT, |event, _| event == "device.graphics")
        .expect("device.graphics");
    assert_eq!(event["graphics"]["mode"], "guest-cpu");
    assert_eq!(
        event["graphics"]["fallback"],
        "gfxstream could not start on the GPU"
    );
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
    let info = cli
        .call("devices.get", Some(json!({ "device": "Phone" })))
        .unwrap();
    assert_eq!(info["state"], "stopped");
    assert_eq!(info["graphics"]["requested"], "auto");
}

#[test]
fn the_host_check_is_kept_until_a_refresh() {
    let setup = service("host-check");
    let cli = common::client(&setup, "luzctl/0.1.0");
    let first = cli.call("host.check", Some(json!({}))).unwrap();
    assert_eq!(first["gpu"]["tier"], "software");
    let row = first["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "gpu.vulkan")
        .cloned()
        .expect("gpu.vulkan row");
    assert_eq!(row["status"], "warning");
    // What the stream of a device drawn by the processor gets: only encoders that ran.
    let encoders = luz_stream::encoders::list(None);
    let codecs: Vec<&str> = encoders
        .iter()
        .map(|encoder| encoder.codec.word())
        .collect();
    let listed = first["encoders"].as_array().unwrap();
    let listed: Vec<&str> = listed
        .iter()
        .map(|e| e["codec"].as_str().unwrap())
        .collect();
    assert_eq!(listed, codecs);
    let kept = cli.call("host.check", Some(json!({}))).unwrap();
    assert_eq!(kept["checked_at_ms"], first["checked_at_ms"]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let again = cli
        .call("host.check", Some(json!({ "refresh": true })))
        .unwrap();
    assert_ne!(again["checked_at_ms"], first["checked_at_ms"]);
}
