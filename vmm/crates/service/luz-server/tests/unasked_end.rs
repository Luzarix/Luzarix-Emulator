// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A device that ends before Android has started, although nobody stopped it: the client is told why.

mod common;

use common::{WAIT, client, config, service_with};
use serde_json::json;

#[test]
fn a_device_that_ends_during_its_boot_says_why() {
    let setup = service_with("unasked", |root, _| {
        let image = root.join("images").join("android-17-x86_64-luz");
        std::fs::write(image.join(luz_runner::fake::START_FILE), "fails").unwrap();
    });
    let client = client(&setup, "manager/1");
    let created = json!({ "name": "Phone", "config": config() });
    client.call("devices.create", Some(created)).unwrap();
    let phone = || Some(json!({ "device": "Phone" }));
    client.call("devices.start", phone()).unwrap();
    let ended = client
        .wait_for(WAIT, |event, params| {
            event == "device.state" && params["state"] == "stopped"
        })
        .expect("the device ends")
        .1;
    let error = ended["error"].as_str().expect("a reason");
    assert!(error.contains("before Android had started"), "{error}");
    let kept = client.call("devices.get", phone()).unwrap();
    assert_eq!(kept["error"], ended["error"]);
}
