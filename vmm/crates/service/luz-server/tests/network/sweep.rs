// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tokens with fewer rights (ADR 0044): every method of the contract that `session.hello` leaves out.

use serde_json::{Value, json};

use crate::common::{client, config};
use crate::net;
use crate::rights::{create, kind, sign_in};

/// Params that every method takes, so that a refusal is the token's and not the params'.
fn params(method: &str) -> Option<Value> {
    let device = json!({ "device": "Phone" });
    let params = match method {
        "service.info" | "images.list" | "layers.list" | "devices.list" | "stream.list"
        | "runtime.list" | "profiles.list" | "proxies.list" | "access.list" => return None,
        "session.hello" => json!({ "client": "far/1.0", "versions": ["1.9"] }),
        "images.info"
        | "images.delete"
        | "images.pull"
        | "images.prepare"
        | "images.prepare_cancel"
        | "images.prepared_delete" => json!({ "image": "none" }),
        "images.import"
        | "layers.add"
        | "layers.check"
        | "layers.build"
        | "layers.build_cancel" => {
            json!({ "path": "nowhere" })
        }
        "layers.delete" => json!({ "layer": "none" }),
        "layers.refresh" => json!({ "layer": "none", "device": "Phone" }),
        "devices.create" => json!({ "name": "Second", "config": config() }),
        "devices.clone" => json!({ "device": "Phone", "name": "Second" }),
        "devices.get" | "devices.update" | "devices.delete" | "devices.start" | "devices.stop"
        | "devices.kill" | "devices.diagnose" | "devices.suspend" | "snapshots.list"
        | "device.endpoint" => device,
        "snapshots.save" | "snapshots.load" | "snapshots.delete" => {
            json!({ "device": "Phone", "name": "one" })
        }
        "device.call" => json!({ "device": "Phone", "method": "vm.status" }),
        "device.subscribe" => json!({ "device": "Phone", "events": [] }),
        "stream.start" => json!({ "device": "Phone", "url": "http://192.0.2.1/" }),
        "stream.stop" => json!({ "stream": "none" }),
        "pull.cancel" => json!({ "item": "none" }),
        "proxies.add" => json!({ "url": "http://192.0.2.1:80" }),
        "proxies.import" => json!({ "text": "192.0.2.1:80" }),
        "proxies.update" | "proxies.delete" | "proxies.check" | "proxies.rotate" => {
            json!({ "proxy": "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35" })
        }
        "access.add" | "access.remove" => json!({ "name": "another" }),
        "service.shutdown" | "host.check" | "catalog.list" | "runtime.pull"
        | "network.operators" | "access.set_network" => json!({}),
        other => panic!("give `{other}` params here"),
    };
    Some(params)
}

/// What `session.hello` leaves out is refused, for every method of the contract and every kind of token.
#[test]
fn every_method_that_is_not_listed_is_refused() {
    let net = net("sweep", "");
    let near = client(&net.setup, "near/1.0");
    let id = create(&near, "Phone");
    let mut before = 0;
    for (rights, devices) in [
        ("view", &[&id][..]),
        ("control", &[&id][..]),
        ("view", &[][..]),
        ("control", &[][..]),
        ("manage", &[][..]),
    ] {
        let (mut far, hello) = sign_in(&net, rights, devices);
        let listed = hello["methods"].as_array().unwrap();
        assert!(
            listed.len() > before || rights == "view",
            "{rights} adds something"
        );
        before = listed.len();
        for entry in luz_api::protocol::METHODS {
            let params = params(entry.name);
            if !listed.contains(&json!(entry.name)) {
                let refused = far.call(entry.name, params);
                assert_eq!(kind(&refused), "not_permitted", "{rights}: {}", entry.name);
                assert_eq!(refused.unwrap_err()["data"]["detail"], entry.name);
            }
        }
    }
    assert!(!net.setup.service.shutdown_requested());
    let devices = near.call("devices.list", None).unwrap();
    assert_eq!(devices["devices"].as_array().unwrap().len(), 1);
}
