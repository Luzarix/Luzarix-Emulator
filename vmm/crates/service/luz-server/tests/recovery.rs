// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Restart after a failure (ADR 0046): a failed virtual machine starts again, with the files of the failed run kept;
//! an end Android asked for, an end during the boot and `after_failure: false` leave the device stopped.
#![cfg(windows)]
#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::{Setup, WAIT, client, config, service, service_with, state_event};
use luz_api_client::Client;
use luz_library::paths::DataDirs;
use luz_runner::fake::{
    ANDROID_OFF_FILE, FROZEN_FILE, RUNTIME_CRASH_FILE, START_FILE, VM_FAILURE_FILE,
};
use serde_json::{Value, json};

/// Longer than the first pause before a restart.
const NO_RESTART: Duration = Duration::from_secs(7);

/// A device `Phone` with `recovery`, its folder prepared with the file `marker`, started.
fn started(setup: &Setup, cli: &Client, recovery: Value, marker: &str) -> PathBuf {
    let mut config = config();
    if !recovery.is_null() {
        config["recovery"] = recovery;
    }
    let info = cli
        .call(
            "devices.create",
            Some(json!({ "name": "Phone", "config": config })),
        )
        .unwrap();
    let folder = DataDirs::under(&setup.root).device(info["id"].as_str().unwrap());
    fs::create_dir_all(&folder).unwrap();
    if !marker.is_empty() {
        fs::write(folder.join(marker), "").unwrap();
    }
    cli.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    folder
}

fn restarted(cli: &Client, within: Duration) -> Option<Value> {
    cli.wait_for(within, |event, params| {
        event == "device.state" && params["state"] == "starting" && params.get("restart").is_some()
    })
    .map(|(_, params)| params)
}

#[test]
fn a_failed_virtual_machine_is_started_again_and_its_files_are_kept() {
    let setup = service("vmfail");
    let cli = client(&setup, "luzctl/0.1.0");
    let folder = started(&setup, &cli, Value::Null, VM_FAILURE_FILE);
    let stopped = state_event(&cli, "stopped");
    assert_eq!(stopped["cause"], "vm_failed");
    assert!(stopped["error"].as_str().unwrap().contains("code 7"));
    let starting = restarted(&cli, WAIT).expect("the service's restart");
    assert_eq!(starting["restart"]["attempt"], 1);
    state_event(&cli, "running");
    let runs: Vec<_> = fs::read_dir(folder.join("failed")).unwrap().collect();
    assert_eq!(runs.len(), 1);
    assert!(runs[0].as_ref().unwrap().path().join("exit.json").is_file());
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}

#[test]
fn a_device_whose_runtime_crashed_is_started_again() {
    let setup = service("runtimecrash");
    let cli = client(&setup, "luzctl/0.1.0");
    let folder = started(&setup, &cli, Value::Null, RUNTIME_CRASH_FILE);
    let stopped = state_event(&cli, "stopped");
    assert_eq!(stopped["cause"], "vm_failed");
    assert!(stopped["error"].as_str().unwrap().contains("luzvm"));
    let starting = restarted(&cli, WAIT).expect("the service's restart");
    assert_eq!(starting["restart"]["attempt"], 1);
    state_event(&cli, "running");
    assert!(folder.join("failed").is_dir());
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}

#[test]
fn a_device_that_android_switched_off_stays_off() {
    let setup = service("androidoff");
    let cli = client(&setup, "luzctl/0.1.0");
    let folder = started(&setup, &cli, Value::Null, ANDROID_OFF_FILE);
    let stopped = state_event(&cli, "stopped");
    assert!(stopped.get("cause").is_none());
    assert!(restarted(&cli, NO_RESTART).is_none());
    assert!(!folder.join("failed").exists());
}

#[test]
fn a_failure_during_the_boot_is_not_tried_again() {
    let setup = service_with("bootfail", |root, _| {
        let image = root.join("images").join("android-17-x86_64-luz");
        fs::write(image.join(START_FILE), "crashes").unwrap();
    });
    let cli = client(&setup, "luzctl/0.1.0");
    let folder = started(&setup, &cli, Value::Null, "");
    let stopped = state_event(&cli, "stopped");
    assert_eq!(stopped["cause"], "vm_failed");
    assert!(restarted(&cli, NO_RESTART).is_none());
    assert!(folder.join("failed").is_dir());
}

#[test]
fn after_failure_off_leaves_the_device_stopped() {
    let setup = service("noretry");
    let cli = client(&setup, "luzctl/0.1.0");
    let off = json!({ "after_failure": false });
    started(&setup, &cli, off, VM_FAILURE_FILE);
    let stopped = state_event(&cli, "stopped");
    assert_eq!(stopped["cause"], "vm_failed");
    assert!(restarted(&cli, NO_RESTART).is_none());
}

#[test]
fn a_frozen_device_is_ended_and_started_again_only_with_when_frozen() {
    let setup = service("frozen");
    let cli = client(&setup, "luzctl/0.1.0");
    let on = json!({ "when_frozen": true });
    started(&setup, &cli, on, FROZEN_FILE);
    let stopped = state_event(&cli, "stopped");
    assert_eq!(stopped["cause"], "not_responding");
    assert!(stopped.get("by").is_none());
    assert!(
        stopped["error"]
            .as_str()
            .unwrap()
            .contains("did not respond")
    );
    let starting = restarted(&cli, WAIT).expect("the service's restart");
    assert_eq!(starting["restart"]["attempt"], 1);
    state_event(&cli, "running");
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}

#[test]
fn a_frozen_device_is_left_alone_without_it() {
    let setup = service("frozenoff");
    let cli = client(&setup, "luzctl/0.1.0");
    started(&setup, &cli, Value::Null, FROZEN_FILE);
    state_event(&cli, "running");
    let stopped = cli.wait_for(Duration::from_secs(3), |event, params| {
        event == "device.state" && params["state"] == "stopped"
    });
    assert!(stopped.is_none());
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}
