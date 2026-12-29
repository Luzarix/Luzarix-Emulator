// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `layers.refresh` (ADR 0016) over the service's endpoint with a runtime without VMs: what it refuses, and a device
//! whose apps did not update themselves.
#![cfg(windows)]

mod common;

use std::fs;

use common::{WAIT, client, kind, service, state_event};
use luz_api_client::Client;
use serde_json::json;

/// An image that mounts layers and the layer `google-services` (one app folder, no real APK).
fn image_and_layer(setup: &common::Setup) {
    let image = setup.root.join("images").join("android-17-x86_64-layers");
    fs::create_dir_all(&image).expect("image folder");
    let pack = r#"{"kind":"image","version":"2026.12.9","platform":{"arch":"x86_64"},
        "android":{"version":"17","api_level":37,"variant":"luz","features":["layers"]},"files":[{"size_bytes":1}]}"#;
    fs::write(image.join("pack.json"), pack).expect("pack");
    let folder = setup
        .root
        .join("data")
        .join("layers")
        .join("google-services");
    let tree = setup.root.join("tree");
    fs::create_dir_all(tree.join("product/priv-app/GmsCore")).expect("tree");
    fs::write(
        tree.join("product/priv-app/GmsCore/GmsCore.apk"),
        b"not a real apk",
    )
    .expect("apk");
    fs::create_dir_all(&folder).expect("layer folder");
    luz_layers::erofs::build(
        &tree,
        &folder.join(luz_library::layers::IMAGE),
        luz_layers::LABEL,
    )
    .expect("image");
    let layer = json!({ "id": "google-services", "name": "Google services", "kind": "google_services",
        "arch": "x86_64", "api_level": 37, "partitions": ["product"], "packages": ["com.google.android.gms"],
        "added_permissions": 0, "source": { "name": "gapps.zip" }, "size_bytes": 1, "devices": 0,
        "added_at_ms": 1 });
    fs::write(folder.join("layer.json"), layer.to_string()).expect("layer");
}

#[test]
fn a_refresh_needs_a_running_device_with_the_layer_and_an_updated_app() {
    let setup = service("refresh");
    image_and_layer(&setup);
    let cli = client(&setup, "luzctl/0.1.0");
    let watcher = Client::connect_to(&setup.endpoint, "watcher/0.1.0", &["device.state"], WAIT)
        .expect("client");
    let with_layer = json!({ "luz_config": "1.2", "profile": "testing",
        "image": { "id": "android-17-x86_64-layers" }, "layers": ["google-services"] });
    let without = json!({ "luz_config": "1.2", "profile": "testing", "image": { "id": "android-17-x86_64-layers" } });
    cli.call(
        "devices.create",
        Some(json!({ "name": "G", "config": with_layer })),
    )
    .unwrap();
    cli.call(
        "devices.create",
        Some(json!({ "name": "P", "config": without })),
    )
    .unwrap();
    let refresh = |device: &str| {
        cli.call(
            "layers.refresh",
            Some(json!({ "layer": "google-services", "device": device })),
        )
    };
    assert_eq!(kind(refresh("P")), "invalid_params");
    assert_eq!(kind(refresh("G")), "vm_state");
    cli.call("devices.start", Some(json!({ "device": "G" })))
        .unwrap();
    state_event(&watcher, "running");
    assert_eq!(
        kind(refresh("G")),
        "invalid_params",
        "no app of the layer updated itself"
    );
    let layers = cli.call("layers.list", None).unwrap();
    assert_eq!(
        layers["layers"].as_array().unwrap().len(),
        1,
        "a failed refresh leaves nothing behind"
    );
    assert!(
        !setup.root.join("data/layers").read_dir().unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".refresh")
        })
    );
}
