// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a client over the network can do: the same API, the same events, without what touches the computer.

use serde_json::json;

use crate::common::{WAIT, client, config, state_event};
use crate::net;
use crate::socket::connect;

#[test]
fn both_ways_see_each_other() {
    let net = net("both", "");
    let token = net.token("laptop");
    let mut far = connect(net.address, &token, "far/1.0");
    let near = client(&net.setup, "near/1.0");

    let create = json!({ "name": "Phone", "config": config() });
    let made = far.call("devices.create", Some(create)).unwrap();
    assert_eq!(made["creator"], "far");
    let added = near.wait_for(WAIT, |event, _| event == "device.added");
    assert_eq!(added.unwrap().1["id"], made["id"]);

    near.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    let running = far.wait(|message| {
        message["method"] == "device.state" && message["params"]["state"] == "running"
    });
    assert_eq!(running["params"]["device"], made["id"]);
    let tap = json!({ "device": "Phone", "method": "vm.status" });
    assert!(far.call("device.call", Some(tap)).is_ok());

    far.call("devices.stop", Some(json!({ "device": "Phone" })))
        .unwrap();
    assert_eq!(state_event(&near, "stopped")["by"], "far");
    // The network client that goes leaves the pipe and its devices as they are.
    drop(far);
    let listed = near.call("devices.list", None).unwrap();
    assert_eq!(listed["devices"][0]["name"], "Phone");
}

#[test]
fn what_touches_the_computer_is_refused() {
    let net = net("refused", "");
    let token = net.token("laptop");
    let mut far = connect(net.address, &token, "far/1.0");
    let hello = far.hello("far/1.0");
    let methods = hello["methods"].as_array().unwrap();
    assert!(methods.contains(&json!("devices.start")));
    assert!(!methods.contains(&json!("service.shutdown")));
    assert!(!methods.contains(&json!("access.add")));

    let near = client(&net.setup, "near/1.0");
    let create = json!({ "name": "Phone", "config": config() });
    near.call("devices.create", Some(create)).unwrap();
    near.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    state_event(&near, "running");
    let shot = net.setup.root.join("shot.png");
    let device =
        |method: &str, params| json!({ "device": "Phone", "method": method, "params": params });
    for (method, params) in [
        ("service.shutdown", json!({ "stop_devices": true })),
        ("images.import", json!({ "path": net.setup.root })),
        ("layers.add", json!({ "path": net.setup.root })),
        ("device.endpoint", json!({ "device": "Phone" })),
        (
            "device.call",
            device("display.screenshot", json!({ "path": shot })),
        ),
        ("device.call", device("display.frames", json!({}))),
        ("device.call", device("file.put", json!({ "file": shot }))),
        ("device.call", device("later.method", json!({}))),
    ] {
        let error = far.call(method, Some(params.clone())).unwrap_err();
        assert_eq!(error["data"]["kind"], "not_permitted", "{method} {params}");
    }
    assert!(!shot.exists() && !net.setup.service.shutdown_requested());
    // The pipe still has them.
    let endpoint = near.call("device.endpoint", Some(json!({ "device": "Phone" })));
    assert!(endpoint.is_ok());
    near.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}

#[test]
fn kept_answers_belong_to_their_token() {
    let net = net("kept", "");
    let (one, two) = (net.token("one"), net.token("two"));
    let near = client(&net.setup, "near/1.0");
    let create = |name: &str| Some(json!({ "name": name, "config": config() }));
    near.call_once("devices.create", create("Near"), "r-1")
        .unwrap();

    let mut first = connect(net.address, &one, "first/1.0");
    let mut second = connect(net.address, &two, "second/1.0");
    let made = first.call_as("devices.create", create("First"), Some("r-1"));
    assert_eq!(
        made.clone().unwrap()["name"],
        "First",
        "not the pipe's answer"
    );
    let made_again = first.call_as("devices.create", create("First"), Some("r-1"));
    assert_eq!(made_again, made, "a retry is answered once");
    let other = second.call_as("devices.create", create("Second"), Some("r-1"));
    assert_eq!(
        other.unwrap()["name"],
        "Second",
        "not the first one's answer"
    );
}
