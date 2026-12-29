// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use luz_api::protocol::{Call, ErrorKind};
use luz_control::protocol::CatalogEntry;
use serde_json::json;

use super::*;
use crate::service::Failure;

pub(super) fn remote(rights: Rights, devices: Option<&[&str]>) -> Remote {
    Remote {
        token: [1; 32],
        grant: Grant {
            rights,
            devices: devices.map(|ids| ids.iter().map(ToString::to_string).collect()),
        },
        address: "192.0.2.5".parse().unwrap(),
    }
}

fn call(method: &str, params: serde_json::Value) -> Call {
    serde_json::from_value(json!({ "method": method, "params": params })).unwrap()
}

fn nested(method: &str) -> Call {
    call(
        "device.call",
        json!({ "device": "Phone", "method": method }),
    )
}

pub(super) fn refusal(result: Result<(), Failure>) -> (String, String) {
    let failure = result.unwrap_err();
    assert_eq!(failure.data.kind, ErrorKind::NotPermitted);
    (failure.message, failure.data.detail.unwrap_or_default())
}

/// The table has every entry of the contract once and nothing else.
fn decided(table: &[Row], contract: &[CatalogEntry]) {
    let mut ours: Vec<&str> = table.iter().map(|(name, _)| *name).collect();
    let mut theirs: Vec<&str> = contract.iter().map(|entry| entry.name).collect();
    ours.sort_unstable();
    theirs.sort_unstable();
    assert_eq!(
        ours, theirs,
        "decide in remote.rs what a remote client may do"
    );
}

#[test]
fn everything_is_decided() {
    decided(METHODS, luz_api::protocol::METHODS);
    decided(EVENTS, luz_api::protocol::EVENTS);
    decided(DEVICE_METHODS, luz_control::protocol::METHODS);
    decided(DEVICE_EVENTS, luz_control::protocol::EVENTS);
}

fn never(table: &[Row]) -> Vec<&'static str> {
    let refused = |row: &&Row| matches!(row.1, Never(_));
    table
        .iter()
        .filter(refused)
        .map(|(name, _)| *name)
        .collect()
}

#[test]
fn what_touches_this_computer_is_refused() {
    let expected = [
        "service.shutdown",
        "images.import",
        "layers.add",
        "layers.check",
        "layers.build",
        "layers.build_cancel",
        "devices.diagnose",
        "device.endpoint",
        "access.list",
        "access.add",
        "access.remove",
        "access.set_network",
    ];
    assert_eq!(never(METHODS), expected);
    let manager = remote(Rights::Manage, None);
    assert!(!manager.has_method("service.shutdown") && manager.has_method("devices.delete"));
    assert!(
        !manager.has_method("devices.explode"),
        "unknown methods are refused"
    );
    assert!(manager.check(&nested("input.touch")).is_ok());
    for method in [
        "display.screenshot",
        "display.frames",
        "audio.input.set",
        "audio.listen",
        "camera.source.set",
        "camera.webcams",
        "app.install",
        "file.put",
        "agent.trace",
        "later.method",
    ] {
        assert_eq!(refusal(manager.check(&nested(method))).1, method);
    }
}

/// The names a client with `rights` has in `table`, beyond those of the level before.
fn added(table: &[Row], rights: Rights) -> Vec<&'static str> {
    let row = |row: &&Row| matches!(row.1, From(level, _) if level == rights);
    table.iter().filter(row).map(|(name, _)| *name).collect()
}

#[test]
fn control_adds_work_in_a_device() {
    assert_eq!(
        added(METHODS, Rights::Control),
        [
            "devices.start",
            "devices.stop",
            "devices.kill",
            "devices.suspend"
        ]
    );
    let nested = added(DEVICE_METHODS, Rights::View);
    let reads = |name: &&str| {
        ["status", "stats", "health", "list", "info"]
            .iter()
            .any(|end| name.ends_with(end))
    };
    assert!(nested.iter().all(reads), "{nested:?}");
    let managed = added(DEVICE_METHODS, Rights::Manage);
    for name in ["vm.kill", "vm.shutdown", "net.proxy.set", "agent.root.set"] {
        assert!(managed.contains(&name), "{name}");
    }
}

#[test]
fn a_level_refuses_with_the_one_that_is_needed() {
    let viewer = remote(Rights::View, None);
    let (message, detail) = refusal(viewer.check(&nested("input.touch")));
    assert_eq!(detail, "input.touch");
    assert_eq!(
        message,
        "`input.touch` needs a token with the level `control`, not `view`"
    );
    let start = call("devices.start", json!({ "device": "Phone" }));
    assert!(viewer.check(&start).is_err());
    let worker = remote(Rights::Control, None);
    assert!(worker.check(&start).is_ok() && worker.check(&nested("vm.status")).is_ok());
    let subscribe = |event: &str| {
        call(
            "device.subscribe",
            json!({ "device": "Phone", "events": ["vm.boot_completed", event] }),
        )
    };
    assert!(viewer.check(&subscribe("vm.health_issue")).is_ok());
    assert_eq!(
        refusal(viewer.check(&subscribe("agent.clipboard_changed"))).1,
        "agent.clipboard_changed"
    );
    assert!(worker.check(&subscribe("agent.clipboard_changed")).is_ok());
    assert!(viewer.check(&subscribe("later.event")).is_err());
}

/// No `force` below `manage`, also in a method that is added later.
#[test]
fn members_that_need_manage() {
    let worker = remote(Rights::Control, None);
    let manager = remote(Rights::Manage, None);
    let contract: serde_json::Value =
        serde_json::from_str(&luz_api::protocol::api_schema_text()).unwrap();
    let methods = contract["x-lea-methods"].as_object().unwrap();
    let with_force: Vec<&str> = luz_api::protocol::METHODS
        .iter()
        .map(|entry| entry.name)
        .filter(|name| {
            let params = methods[*name]["params"]["$ref"].as_str().unwrap_or("#");
            let schema = contract.pointer(&params[1..]).unwrap();
            !schema["properties"]["force"].is_null()
        })
        .collect();
    assert_eq!(
        with_force,
        [
            "devices.update",
            "devices.delete",
            "devices.stop",
            "devices.kill",
            "devices.suspend",
            "snapshots.save",
            "snapshots.load",
            "snapshots.delete"
        ]
    );
    for method in with_force {
        let mut params = json!({ "device": "Phone", "force": true });
        if method.starts_with("snapshots.") {
            params["name"] = json!("before");
        }
        let forced = call(method, params);
        assert_eq!(refusal(worker.check(&forced)).1, method);
        assert!(manager.check(&forced).is_ok());
    }
    let again = call("host.check", json!({ "refresh": true }));
    assert_eq!(refusal(worker.check(&again)).1, "host.check");
    assert!(worker.check(&call("host.check", json!({}))).is_ok());
}

#[test]
fn a_token_for_some_devices_has_nothing_about_all() {
    let one = remote(Rights::Control, Some(&["a"]));
    assert!(one.sees("a") && !one.sees("b") && !one.manages());
    let has: Vec<&str> = METHODS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| one.has_method(name))
        .collect();
    assert_eq!(
        has,
        [
            "session.hello",
            "service.info",
            "host.check",
            "devices.list",
            "devices.get",
            "devices.start",
            "devices.stop",
            "devices.kill",
            "devices.suspend",
            "snapshots.list",
            "device.call",
            "device.subscribe",
            "stream.start",
            "stream.stop",
            "stream.list",
        ]
    );
    let events = EVENTS.iter().filter(|(name, _)| one.has_event(name));
    assert!(
        events.clone().count() == 9
            && events
                .clone()
                .all(|(name, _)| { name.starts_with("device.") || *name == "stream.state" })
    );
    let mut other = json!({ "device": "b", "state": "running" });
    assert!(!one.event("device.state", &mut other));
    let mut unnamed = json!({ "state": "running" });
    assert!(!one.event("device.state", &mut unnamed));
}

#[test]
fn kept_answers_are_apart() {
    let one = remote(Rights::View, None);
    let two = Remote {
        token: [2; 32],
        ..one.clone()
    };
    let status = nested("vm.status");
    let id = |client: &Remote, id: &str, call: &Call| client.request_id(id, call);
    assert_eq!(id(&one, "r-1", &status), id(&one, "r-1", &status));
    assert_ne!(id(&one, "r-1", &status), id(&two, "r-1", &status));
    assert_ne!(id(&one, "r-1", &status), id(&one, "r-2", &status));
    assert_ne!(
        id(&one, "r-1", &status),
        id(&one, "r-1", &nested("audio.status"))
    );
    let list = call("host.check", json!({}));
    assert_ne!(id(&one, "r-1", &status), id(&one, "r-1", &list));
    assert!(id(&one, &"x".repeat(5000), &status).len() <= 64);
}
