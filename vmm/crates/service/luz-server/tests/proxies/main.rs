// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The list of proxies (ADR 0049): its methods, and what devices make of it. Sealing passwords is Windows' only.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod checks;
#[path = "../common/mod.rs"]
mod common;
mod devices;
mod list;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use common::{Setup, WAIT, config, service_with};

/// A service whose runtime pack has a network stack of its own.
fn proxied(tag: &str) -> Setup {
    service_with(tag, |root, _| {
        std::fs::write(root.join("luz-net.exe"), b"").unwrap();
    })
}

/// A client that hears about devices and the list.
fn listener(setup: &Setup) -> Client {
    let events = ["proxy.changed", "device.updated", "device.state"];
    Client::connect_to(&setup.endpoint, "test/1.0", &events, WAIT).unwrap()
}

fn heard(client: &Client) -> bool {
    client
        .wait_for(WAIT, |event, _| event == "proxy.changed")
        .is_some()
}

/// Adds a proxy; its id.
fn add(client: &Client, url: &str) -> String {
    let added = client.call("proxies.add", Some(json!({ "url": url })));
    added.unwrap()["id"].as_str().unwrap().into()
}

fn proxies(client: &Client) -> Vec<Value> {
    let list = client.call("proxies.list", None).unwrap();
    list["proxies"].as_array().unwrap().clone()
}

/// Kind and detail of a refusal.
fn refusal(result: Result<Value, RpcError>) -> (String, String) {
    let error = result.unwrap_err();
    let detail = error.error.as_ref().map(|e| e["data"]["detail"].clone());
    let detail = detail
        .unwrap_or_default()
        .as_str()
        .unwrap_or_default()
        .into();
    (error.kind, detail)
}

fn with_proxy(network: &Value) -> Value {
    let mut config = config();
    config["luz_config"] = json!("1.4");
    config["network"] = network.clone();
    config
}

/// A device that goes through the proxy `id`; its id.
fn device(client: &Client, name: &str, id: &str) -> String {
    let config = with_proxy(&json!({ "mode": "wifi", "proxy_id": id }));
    let made = client.call(
        "devices.create",
        Some(json!({ "name": name, "config": config })),
    );
    made.unwrap()["id"].as_str().unwrap().into()
}
