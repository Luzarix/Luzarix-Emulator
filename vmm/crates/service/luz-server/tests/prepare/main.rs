// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Prepared images through the service's endpoint (ADR 0029), with a runtime without VMs: preparing, new devices from
//! the result, what does not fit, deleting; `ends.rs`: a preparation that does not come to its end.
#![cfg(windows)]

#[path = "../common/mod.rs"]
mod common;
mod ends;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::{Setup, config, kind, service};
use luz_api_client::Client;
use luz_runner::fake::{DISK, IDENTITY_RESET, START_FILE};
use serde_json::{Value, json};

const IMAGE: &str = "android-17-x86_64-luz";
const EVENTS: [&str; 6] = [
    "image.prepare_progress",
    "image.updated",
    "image.removed",
    "device.added",
    "device.state",
    "device.boot_progress",
];
/// For an event that comes in a second, on a busy host in ten: only a failure waits this long.
const WAIT: Duration = Duration::from_secs(60);

fn client(setup: &Setup, name: &str) -> Client {
    Client::connect_to(&setup.endpoint, name, &EVENTS, WAIT).expect("client")
}

fn image() -> Option<Value> {
    Some(json!({ "image": IMAGE }))
}

fn prepared_dir(setup: &Setup) -> PathBuf {
    setup.root.join("data").join("prepared")
}

fn device_file(setup: &Setup, device: &Value, file: &str) -> PathBuf {
    let id = device["id"].as_str().expect("device id");
    setup.root.join("data").join("devices").join(id).join(file)
}

/// What is in the prepared folder, dot folders included.
fn kept(setup: &Setup) -> Vec<String> {
    let Ok(entries) = fs::read_dir(prepared_dir(setup)) else {
        return Vec::new();
    };
    let names = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned());
    names.collect()
}

/// Makes devices of the installed image start as `how` says.
fn starts(setup: &Setup, how: &str) {
    let folder = setup.root.join("images").join(IMAGE);
    fs::write(folder.join(START_FILE), how).expect("start file");
}

fn create(client: &Client, name: &str, config: Value, prepared: Option<bool>) -> Value {
    let mut params = json!({ "name": name, "config": config });
    if let Some(prepared) = prepared {
        params["prepared"] = json!(prepared);
    }
    client.call("devices.create", Some(params)).expect("device")
}

#[test]
fn devices_start_from_a_prepared_image() {
    let setup = service("prepare");
    let cli = client(&setup, "luzctl/0.1.0");
    let plain = create(&cli, "Before", config(), None);
    assert!(plain.get("prepared").is_none());
    cli.wait_for(WAIT, |event, _| event == "device.added");

    let info = cli.call("images.prepare", image()).unwrap();
    assert_eq!(info["prepared"]["size_bytes"], 36);
    let mut stages: Vec<String> = Vec::new();
    while let Some((event, params)) = cli.next_event(Duration::from_millis(200)) {
        // Nobody hears of the hidden device.
        assert!(event.starts_with("image."), "{event} {params}");
        if event == "image.updated" {
            assert_eq!(params["prepared"], info["prepared"]);
        } else if stages.last().map(String::as_str) != params["stage"].as_str() {
            stages.push(params["stage"].as_str().unwrap_or_default().into());
        }
    }
    assert_eq!(stages, ["boot", "settle", "stop", "keep"]);
    assert_eq!(kept(&setup), [IMAGE]);
    let devices = cli.call("devices.list", None).unwrap();
    assert_eq!(devices["devices"].as_array().unwrap().len(), 1);
    let service = cli.call("service.info", None).unwrap();
    assert_eq!(service["devices"], json!({ "total": 1, "running": 0 }));

    let source = fs::read_to_string(prepared_dir(&setup).join(IMAGE).join(DISK)).unwrap();
    let phone = create(&cli, "Phone", config(), None);
    assert_eq!(phone["prepared"], true);
    assert_ne!(phone["id"], source.as_str());
    assert_eq!(
        fs::read_to_string(device_file(&setup, &phone, DISK)).unwrap(),
        source
    );
    assert!(device_file(&setup, &phone, IDENTITY_RESET).is_file());
    assert_eq!(kept(&setup), [IMAGE]);
    let got = cli.call("devices.get", Some(json!({ "device": "Phone" })));
    assert_eq!(got.unwrap()["prepared"], true);

    // Already prepared: the same disk; `again` makes another one.
    let same = cli.call("images.prepare", image()).unwrap();
    assert_eq!(same["prepared"], info["prepared"]);
    let again = json!({ "image": IMAGE, "again": true });
    let newer = cli.call("images.prepare", Some(again)).unwrap();
    assert_ne!(
        newer["prepared"]["prepared_at_ms"],
        info["prepared"]["prepared_at_ms"]
    );
}

#[test]
fn a_device_it_does_not_fit_starts_from_the_plain_image() {
    let setup = service("prepare-fit");
    let cli = client(&setup, "luzctl/0.1.0");
    cli.call("images.prepare", image()).unwrap();
    let mut larger = config();
    larger["disks"] = json!({ "userdata_size_mib": 8192 });
    let mut booted = config();
    booted["boot_properties"] = json!({ "androidboot.fstab_suffix": "cf.ext4.hctr2" });
    let cases = [
        ("A", larger, None),
        ("B", booted, None),
        ("C", config(), Some(false)),
    ];
    for (name, config, prepared) in cases {
        let device = create(&cli, name, config, prepared);
        assert!(device.get("prepared").is_none(), "{name}");
        assert!(!device_file(&setup, &device, DISK).exists(), "{name}");
    }
    assert_eq!(create(&cli, "D", config(), Some(true))["prepared"], true);

    // An older session neither sees the members nor needs them.
    let list = cli.call("images.list", None).unwrap();
    assert!(list["images"][0]["prepared"].is_object());

    // A broken disk is no reason to fail: the device is made as without it.
    fs::remove_file(prepared_dir(&setup).join(IMAGE).join(DISK)).unwrap();
    assert!(create(&cli, "E", config(), None).get("prepared").is_none());
}

#[test]
fn the_disk_is_deleted_alone_and_with_its_image() {
    let setup = service("prepare-delete");
    let cli = client(&setup, "luzctl/0.1.0");
    assert_eq!(
        kind(cli.call("images.prepared_delete", image())),
        "not_found"
    );
    cli.call("images.prepare", image()).unwrap();
    cli.call("images.prepared_delete", image()).unwrap();
    let gone = cli.wait_for(WAIT, |event, params| {
        event == "image.updated" && params.get("prepared").is_none()
    });
    assert!(gone.is_some() && kept(&setup).is_empty());
    cli.call("images.prepare", image()).unwrap();
    cli.call("images.delete", image()).unwrap();
    assert!(kept(&setup).is_empty());
    let unknown = Some(json!({ "image": "android-99" }));
    assert_eq!(kind(cli.call("images.prepare", unknown)), "not_found");
}
