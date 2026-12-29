// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tokens with fewer rights (ADR 0044): each level, and a token for some devices.

use std::net::TcpStream;

use luz_api_client::Client;
use serde_json::{Value, json};

use crate::common::{client, config, state_event};
use crate::socket::{Ws, enter};
use crate::{Net, net};

const EVENTS: [&str; 7] = [
    "device.added",
    "device.updated",
    "device.state",
    "device.removed",
    "device.event",
    "stream.state",
    "image.updated",
];
const SECRET: &str = "socks5://jo:pass-word@192.0.2.9:1080";

/// Signs in with a token of `rights` for `devices`; the client and the answer to its `session.hello`.
pub fn sign_in(net: &Net, rights: &str, devices: &[&Value]) -> (Ws<TcpStream>, Value) {
    let mut params = json!({ "name": format!("t-{rights}-{}", devices.len()), "rights": rights });
    if !devices.is_empty() {
        params["devices"] = json!(devices);
    }
    let mut far = enter(net.address, &net.token_with(params));
    // The name of the client that made the devices: it opens nothing.
    let hello = json!({ "client": "near/1.0", "versions": ["1.9"], "events": EVENTS });
    let hello = far.call("session.hello", Some(hello)).expect("hello");
    (far, hello)
}

pub fn create(near: &Client, name: &str) -> Value {
    let mut config = config();
    config["network"] = json!({ "mode": "wifi", "proxy": SECRET });
    let made = near.call(
        "devices.create",
        Some(json!({ "name": name, "config": config })),
    );
    made.expect("device")["id"].clone()
}

pub fn device(name: &Value) -> Option<Value> {
    Some(json!({ "device": name }))
}

fn on(device: &Value, method: &str) -> Option<Value> {
    Some(json!({ "device": device, "method": method }))
}

pub fn kind(result: &Result<Value, Value>) -> &str {
    let error = result.as_ref().expect_err("refused");
    error["data"]["kind"].as_str().unwrap_or_default()
}

fn event(ws: &mut Ws<TcpStream>, name: &str) -> Value {
    ws.wait(|message| message["method"] == name)["params"].clone()
}

#[test]
fn a_viewer_sees_devices_without_their_secrets() {
    let net = net("view", "");
    let near = client(&net.setup, "near/1.0");
    let (mut far, hello) = sign_in(&net, "view", &[]);
    assert_eq!(hello["rights"], "view");
    let id = create(&near, "Phone");
    let shown = json!({ "mode": "wifi", "proxy": "socks5://192.0.2.9:1080" });
    assert_eq!(event(&mut far, "device.added")["config"]["network"], shown);
    let listed = far.call("devices.list", None).unwrap();
    assert_eq!(listed["devices"][0]["config"]["network"], shown);

    // One request id for two methods: the second gets its own answer, and neither has the password.
    for (method, params) in [
        ("devices.get", device(&json!("Phone"))),
        ("service.info", None),
        ("devices.get", device(&json!("Phone"))),
    ] {
        let answer = far.call_as(method, params, Some("r-1")).unwrap();
        assert!(!answer.to_string().contains("pass-word"), "{method}");
        assert_eq!(method == "service.info", answer["id"].is_null());
    }
    let info = far.call("service.info", None).unwrap();
    assert_eq!(
        (&info["data_dir"], &info["images_dir"]),
        (&json!(""), &json!(""))
    );
    let runtimes = far.call("runtime.list", None).unwrap();
    let folder = net.setup.root.to_string_lossy().replace('\\', "\\\\");
    for answer in [&info, &runtimes] {
        assert!(!answer.to_string().contains(&folder), "{answer}");
    }

    let (mut manager, hello) = sign_in(&net, "manage", &[]);
    assert_eq!(hello["rights"], "manage");
    let whole = manager.call("devices.get", device(&id)).unwrap();
    assert_eq!(whole["config"]["network"]["proxy"], SECRET);
    let info = manager.call("service.info", None).unwrap();
    assert_ne!(info["data_dir"], "");

    near.call(
        "devices.update",
        Some(json!({ "device": id, "name": "Tablet" })),
    )
    .unwrap();
    assert_eq!(
        event(&mut far, "device.updated")["config"]["network"],
        shown
    );
}

#[test]
fn a_viewer_changes_nothing() {
    let net = net("still", "");
    let near = client(&net.setup, "near/1.0");
    let (mut far, _) = sign_in(&net, "view", &[]);
    let id = create(&near, "Phone");
    for method in [
        "devices.start",
        "devices.stop",
        "devices.kill",
        "devices.suspend",
        "devices.delete",
    ] {
        let refused = far.call(method, device(&id));
        assert_eq!(kind(&refused), "not_permitted", "{method}");
    }
    near.call("devices.start", device(&id)).unwrap();
    state_event(&near, "running");
    assert!(far.call("device.call", on(&id, "vm.status")).is_ok());
    assert_eq!(
        kind(&far.call("device.call", on(&id, "vm.kill"))),
        "not_permitted"
    );
    assert_eq!(
        kind(&far.call("host.check", Some(json!({ "refresh": true })))),
        "not_permitted"
    );
    near.call("devices.kill", device(&id)).unwrap();
}

#[test]
fn control_ends_what_its_token_started() {
    let net = net("control", "");
    let near = client(&net.setup, "near/1.0");
    let id = create(&near, "Phone");
    let (mut far, _) = sign_in(&net, "control", &[]);
    far.call("devices.start", device(&id)).unwrap();
    state_event(&near, "running");
    let stopped = far.call("devices.stop", device(&id)).unwrap();
    assert_eq!(stopped["state"], "stopped");
    assert!(!stopped.to_string().contains("pass-word"));

    // Started from this computer: neither the maker's name nor `force` nor the device's own method ends it.
    near.call("devices.start", device(&id)).unwrap();
    state_event(&near, "running");
    for (method, params) in [
        ("devices.stop", device(&id)),
        ("devices.kill", device(&id)),
        ("devices.suspend", device(&id)),
        ("devices.stop", Some(json!({ "device": id, "force": true }))),
        ("device.call", on(&id, "vm.shutdown")),
        ("device.call", on(&id, "vm.kill")),
        (
            "devices.update",
            Some(json!({ "device": id, "name": "Mine" })),
        ),
    ] {
        let refused = far.call(method, params.clone());
        assert_eq!(kind(&refused), "not_permitted", "{method}");
        let message = refused.unwrap_err()["message"].to_string();
        assert!(message.contains("`manage`"), "{message}");
    }
    let state = near.call("devices.get", device(&id)).unwrap();
    assert_eq!(state["state"], "running");
    let (mut manager, _) = sign_in(&net, "manage", &[]);
    let force = Some(json!({ "device": id, "force": true }));
    assert_eq!(
        manager.call("devices.kill", force).unwrap()["state"],
        "stopped"
    );
}

#[test]
fn no_other_device_exists() {
    let net = net("devices", "");
    let near = client(&net.setup, "near/1.0");
    let (mine, other) = (create(&near, "Mine"), create(&near, "Other"));
    let (mut far, hello) = sign_in(&net, "control", &[&mine]);
    let listed = far.call("devices.list", None).unwrap();
    assert_eq!(listed["devices"].as_array().unwrap().len(), 1);
    assert_eq!(listed["devices"][0]["id"], mine);
    let info = far.call("service.info", None).unwrap();
    assert_eq!(info["devices"]["total"], 1);
    assert!(
        !hello["methods"]
            .as_array()
            .unwrap()
            .contains(&json!("images.list"))
    );
    assert_eq!(kind(&far.call("images.list", None)), "not_permitted");

    // The same words for the other one, by its id and its name, and for one that never was.
    near.call("devices.start", device(&other)).unwrap();
    state_event(&near, "running");
    let never = json!("00000000-0000-4000-8000-000000000000");
    let whip = |device: &Value| Some(json!({ "device": device, "url": "http://127.0.0.1:9/a" }));
    for method in [
        "devices.get",
        "devices.start",
        "devices.stop",
        "devices.suspend",
        "snapshots.list",
        "stream.start",
        "device.call",
    ] {
        let mut ask = |name: &Value| {
            let params = match method {
                "stream.start" => whip(name),
                "device.call" => on(name, "vm.status"),
                _ => device(name),
            };
            let error = far.call(method, params).expect_err("no such device");
            error.to_string().replace(name.as_str().unwrap(), "NAME")
        };
        let unknown = ask(&never);
        assert!(unknown.contains("not_found"), "{unknown}");
        for name in [&other, &json!("Other"), &json!("other")] {
            assert_eq!(ask(name), unknown, "{method}");
        }
    }
    let events = json!({ "device": other, "events": ["vm.health_issue"] });
    assert_eq!(
        kind(&far.call("device.subscribe", Some(events))),
        "not_found"
    );

    // Of everything that happened to the other one, and to its stream, nothing came.
    near.call("stream.start", whip(&other)).unwrap();
    near.call("devices.kill", device(&other)).unwrap();
    near.call("devices.delete", device(&other)).unwrap();
    near.call("devices.start", device(&mine)).unwrap();
    let first = far.wait(|message| message["method"].is_string());
    assert_eq!(first["params"]["device"], mine, "{first}");
    near.call("devices.kill", device(&mine)).unwrap();
}

#[test]
fn a_viewer_sends_the_screen_to_itself_or_a_listed_host() {
    let net = net("stream", r#""stream_hosts":["media.invalid","192.0.2.40"]"#);
    let near = client(&net.setup, "near/1.0");
    let id = create(&near, "Phone");
    near.call("devices.start", device(&id)).unwrap();
    state_event(&near, "running");
    let (mut far, _) = sign_in(&net, "view", &[&id]);
    let mut start = |url: &str| {
        let params = json!({ "device": id, "url": url });
        far.call("stream.start", Some(params))
    };
    for url in [
        "http://192.0.2.41/a",
        "http://[::1]:9/a",
        "http://0x7f000001:9/a",
        "http://media.invalid.example/a",
        "http://media.invalid@192.0.2.41/a",
    ] {
        assert_eq!(kind(&start(url)), "not_permitted", "{url}");
    }
    // A listed name is looked up before anything starts, and this one has no address.
    assert_eq!(kind(&start("http://media.invalid/a")), "resource");
    // Its own address. The runtime of the tests has no pictures: the stream ends at once.
    let started = start("http://127.0.0.1:9/secret/whip").unwrap();
    let seen = event(&mut far, "stream.state");
    assert_eq!(
        (&seen["id"], &seen["url"]),
        (&started["id"], &json!("http://127.0.0.1:9"))
    );
    let access = near.call("access.list", None).unwrap();
    assert_eq!(
        access["network"]["stream_hosts"],
        json!(["media.invalid", "192.0.2.40"])
    );
    near.call("devices.kill", device(&id)).unwrap();
}
