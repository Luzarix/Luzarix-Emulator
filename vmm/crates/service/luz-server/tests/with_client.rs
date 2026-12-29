// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Devices started with `stop_with_client` are shut down when their client is gone; all others go on (ADR 0050).
#![cfg(windows)]

mod common;

use std::thread;
use std::time::Duration;

use common::{Setup, client, config, service, state_event};
use luz_api_client::Client;
use serde_json::json;

const GRACE: Duration = Duration::from_millis(400);

/// A service that waits [`GRACE`] for a client, somebody who watches, and an engine with a running device.
fn with_a_device(tag: &str, start: serde_json::Value) -> (Setup, Client, Client) {
    let setup = service(tag);
    setup.service.with_client.set_grace(GRACE);
    let watching = client(&setup, "luzctl/1");
    let engine = client(&setup, "engine/1");
    let phone = json!({ "name": "Phone", "config": config() });
    engine.call("devices.create", Some(phone)).expect("answer");
    engine.call("devices.start", Some(start)).expect("answer");
    state_event(&watching, "running");
    (setup, watching, engine)
}

/// What the end of a program does: closing ends the reader, dropping closes the pipe itself.
fn leaves(client: Client) {
    client.close();
}

fn state(client: &Client) -> String {
    let phone = client
        .call("devices.get", Some(json!({ "device": "Phone" })))
        .expect("answer");
    phone["state"].as_str().expect("answer").to_string()
}

#[test]
fn a_device_is_shut_down_when_its_client_is_gone() {
    let start = json!({ "device": "Phone", "stop_with_client": true });
    let (_setup, watching, engine) = with_a_device("gone", start);
    leaves(engine);
    assert_eq!(state_event(&watching, "stopping")["by"], "engine");
    state_event(&watching, "stopped");
}

#[test]
fn a_client_that_is_still_there_or_comes_back_keeps_its_device() {
    let start = json!({ "device": "Phone", "stop_with_client": true });
    let (setup, watching, first) = with_a_device("back", start);
    let second = client(&setup, "engine/2");
    leaves(first);
    thread::sleep(GRACE * 2);
    assert_eq!(state(&watching), "running");
    leaves(second);
    thread::sleep(GRACE / 4);
    let third = client(&setup, "engine/3");
    thread::sleep(GRACE * 2);
    assert_eq!(state(&watching), "running");
    leaves(third);
    state_event(&watching, "stopped");
}

#[test]
fn a_device_of_nobody_goes_on() {
    let (_setup, watching, engine) = with_a_device("nobody", json!({ "device": "Phone" }));
    leaves(engine);
    thread::sleep(GRACE * 3);
    assert_eq!(state(&watching), "running");
}

#[test]
fn who_starts_the_device_last_decides() {
    let start = json!({ "device": "Phone", "stop_with_client": true });
    let (_setup, watching, engine) = with_a_device("last", start);
    let phone = json!({ "device": "Phone" });
    engine
        .call("devices.stop", Some(phone.clone()))
        .expect("answer");
    state_event(&watching, "stopped");
    watching.call("devices.start", Some(phone)).expect("answer");
    state_event(&watching, "running");
    leaves(engine);
    thread::sleep(GRACE * 3);
    assert_eq!(state(&watching), "running");
}
