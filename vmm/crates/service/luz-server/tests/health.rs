// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Health issues of a running device (ADR 0014) and the resources of a device with Google services, end to end.
#![cfg(windows)]

mod common;

use std::fs;

use common::{WAIT, client, config, service};
use luz_api_client::Client;
use serde_json::json;
#[test]
fn health_issues_reach_clients_and_stay_with_the_device() {
    let setup = service("health");
    let cli = Client::connect_to(
        &setup.endpoint,
        "luzctl/0.1.0",
        &["device.state", "device.health"],
        WAIT,
    )
    .expect("client");
    cli.call(
        "devices.create",
        Some(json!({ "name": "Phone", "config": config() })),
    )
    .unwrap();
    cli.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    let (_, health) = cli
        .wait_for(WAIT, |event, _| event == "device.health")
        .expect("device.health");
    assert_eq!(health["issue"]["kind"], "anr");
    assert_eq!(health["issue"]["count"], 2);
    let info = cli
        .call("devices.get", Some(json!({ "device": "Phone" })))
        .unwrap();
    assert_eq!(info["health"][0]["process"], "com.example");
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
    let info = cli
        .call("devices.get", Some(json!({ "device": "Phone" })))
        .unwrap();
    assert_eq!(info["state"], "stopped");
    assert_eq!(info["health"][0]["count"], 2);
}

#[test]
fn devices_with_google_services_get_four_cpus_and_four_gigabytes() {
    let setup = service("google");
    let image = setup.root.join("images").join("android-17-x86_64-layers");
    fs::create_dir_all(&image).expect("image folder");
    let pack = r#"{"kind":"image","version":"2026.12.9","platform":{"arch":"x86_64"},
        "android":{"version":"17","api_level":37,"variant":"luz","features":["layers"]},"files":[{"size_bytes":1}]}"#;
    fs::write(image.join("pack.json"), pack).expect("pack");
    let layer = json!({ "id": "google-services", "name": "Google services", "kind": "google_services",
        "arch": "x86_64", "api_level": 37, "partitions": ["product"], "packages": ["com.google.android.gms"],
        "added_permissions": 0, "source": { "name": "gapps.zip" }, "size_bytes": 1, "devices": 0,
        "added_at_ms": 1 });
    let folder = setup
        .root
        .join("data")
        .join("layers")
        .join("google-services");
    fs::create_dir_all(&folder).expect("layer folder");
    fs::write(folder.join("layer.json"), layer.to_string()).expect("layer");
    fs::write(folder.join(luz_library::layers::IMAGE), b"erofs").expect("layer image");
    let cli = client(&setup, "luzctl/0.1.0");
    let base = json!({ "luz_config": "1.2", "profile": "testing",
        "image": { "id": "android-17-x86_64-layers" }, "layers": ["google-services"] });
    let google = cli
        .call(
            "devices.create",
            Some(json!({ "name": "G", "config": base })),
        )
        .unwrap();
    assert_eq!(google["config"]["cpu"]["count"], 4);
    assert_eq!(google["config"]["memory"]["size_mib"], 4096);
    let mut chosen = base.clone();
    chosen["cpu"] = json!({ "count": 2 });
    let small = cli
        .call(
            "devices.create",
            Some(json!({ "name": "S", "config": chosen })),
        )
        .unwrap();
    assert_eq!(small["config"]["cpu"]["count"], 2);
    assert_eq!(small["config"]["memory"]["size_mib"], 4096);
    let plain = cli
        .call(
            "devices.create",
            Some(json!({ "name": "P", "config": config() })),
        )
        .unwrap();
    // A small computer writes its own smaller sizes (ADR 0046), never these.
    assert_ne!(plain["config"]["cpu"]["count"], 4);
    assert_ne!(plain["config"]["memory"]["size_mib"], 4096);
}
