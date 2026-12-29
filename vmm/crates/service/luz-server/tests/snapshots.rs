// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Suspended devices and snapshots (ADR 0040) through the service, over a runtime without VMs.
#![cfg(windows)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::{Setup, client, config, kind, service, service_with, state_event};
use luz_api_client::Client;
use luz_library::paths::DataDirs;
use luz_runner::fake::{DISK, START_FILE};
use serde_json::{Value, json};

fn call(client: &Client, method: &str, params: Value) -> Value {
    client.call(method, Some(params)).expect(method)
}

/// A device `Phone` that runs; its folder.
fn phone(setup: &Setup, client: &Client) -> PathBuf {
    let params = json!({ "name": "Phone", "config": config() });
    let info = call(client, "devices.create", params);
    call(client, "devices.start", json!({ "device": "Phone" }));
    state_event(client, "running");
    DataDirs::under(&setup.root).device(info["id"].as_str().expect("an id"))
}

#[test]
fn a_suspended_device_goes_on_at_its_next_start_and_boots_when_asked() {
    let setup = service("suspend");
    let cli = client(&setup, "luzctl/0.1.0");
    phone(&setup, &cli);
    let phone = json!({ "device": "Phone" });
    let info = call(&cli, "devices.suspend", phone.clone());
    assert_eq!(
        (&info["state"], &info["suspended"]),
        (&json!("stopped"), &json!(true))
    );
    let stopped = state_event(&cli, "stopped");
    assert_eq!(stopped["by"], "luzctl");
    assert!(stopped.get("error").is_none(), "{stopped}");
    let copy = json!({ "device": "Phone", "name": "Copy" });
    assert_eq!(kind(cli.call("devices.clone", Some(copy))), "vm_state");
    call(&cli, "devices.start", phone.clone());
    state_event(&cli, "running");
    let info = call(&cli, "devices.get", phone.clone());
    assert_eq!(info["restored"]["resumed"], true, "{info}");
    assert!(info.get("suspended").is_none(), "used up: {info}");
    call(&cli, "devices.suspend", phone.clone());
    call(
        &cli,
        "devices.start",
        json!({ "device": "Phone", "cold": true }),
    );
    state_event(&cli, "running");
    let info = call(&cli, "devices.get", phone.clone());
    assert!(info.get("restored").is_none(), "{info}");
    call(&cli, "devices.kill", phone.clone());
    assert_eq!(kind(cli.call("devices.suspend", Some(phone))), "vm_state");
}

#[test]
fn a_device_that_could_not_be_saved_runs_on() {
    let setup = service_with("unsaved", |root, _| {
        let image = root.join("images").join("android-17-x86_64-luz");
        fs::write(image.join(START_FILE), "unsaved").unwrap();
    });
    let cli = client(&setup, "luzctl/0.1.0");
    phone(&setup, &cli);
    let refused = cli.call("devices.suspend", Some(json!({ "device": "Phone" })));
    assert_eq!(kind(refused), "resource");
    let info = call(&cli, "devices.get", json!({ "device": "Phone" }));
    assert_eq!(info["state"], "running");
    call(&cli, "devices.stop", json!({ "device": "Phone" }));
}

#[test]
fn a_snapshot_is_saved_loaded_into_a_running_device_and_deleted() {
    let setup = service("snapshots");
    let cli = client(&setup, "luzctl/0.1.0");
    let folder = phone(&setup, &cli);
    let named = |name: &str| json!({ "device": "Phone", "name": name });
    let saved = call(&cli, "snapshots.save", named("clean"));
    assert_eq!(saved["name"], "clean");
    let other = client(&setup, "other/1");
    let foreign = other.call("snapshots.save", Some(named("theirs")));
    assert_eq!(kind(foreign), "force_required");
    let list = call(&other, "snapshots.list", json!({ "device": "Phone" }));
    assert_eq!(list["snapshots"].as_array().unwrap().len(), 1, "{list}");
    let missing = cli.call("snapshots.load", Some(named("missing")));
    assert_eq!(kind(missing), "not_found");
    let info = call(&cli, "devices.get", json!({ "device": "Phone" }));
    assert_eq!(info["state"], "running", "a wrong name ends nothing");
    let kept = fs::read(folder.join(DISK)).unwrap();
    fs::write(folder.join(DISK), "changed since").unwrap();
    call(&cli, "snapshots.load", named("clean"));
    assert_eq!(fs::read(folder.join(DISK)).unwrap(), kept);
    state_event(&cli, "stopped");
    state_event(&cli, "running");
    call(&cli, "devices.stop", json!({ "device": "Phone" }));
    call(&cli, "snapshots.save", named("off"));
    let info = call(&cli, "snapshots.load", named("off"));
    assert_eq!(info["state"], "stopped", "a device that was off stays off");
    call(&cli, "snapshots.delete", named("clean"));
    assert_eq!(
        kind(cli.call("snapshots.delete", Some(named("clean")))),
        "not_found"
    );
    let bad = cli.call("snapshots.delete", Some(named("../devices")));
    assert_eq!(kind(bad), "invalid_params");
}
