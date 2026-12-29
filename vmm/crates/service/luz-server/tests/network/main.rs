// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The API over the network (ADR 0031) with a runtime without VMs, on 127.0.0.1 and a port the system chooses:
//! `entry.rs` who gets in, `sessions.rs` what they can do there, `limits.rs` the limits, `encrypted.rs` TLS,
//! `switch.rs` switching it while the service runs, `rights.rs` and `sweep.rs` tokens with fewer rights (ADR 0044).
#![cfg(windows)]

mod asleep;
#[path = "../common/mod.rs"]
mod common;
mod encrypted;
mod entry;
mod limits;
mod proxies;
mod rights;
mod sessions;
mod socket;
mod sweep;
mod switch;

use std::fs;
use std::net::SocketAddr;
use std::sync::Mutex;

use common::{Setup, client, service};
use luz_api::types::access::NetworkAccess;
use luz_server::network;
use serde_json::{Value, json};

/// Lines of the service's log, of every test of this program.
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(line: &str) {
    LOG.lock().expect("log").push(line.into());
}

fn logged(text: &str) -> bool {
    LOG.lock()
        .expect("log")
        .iter()
        .any(|line| line.contains(text))
}

/// A service that listens on loopback with the members of `network` in its settings.
struct Net {
    setup: Setup,
    state: NetworkAccess,
    address: SocketAddr,
}

fn net(tag: &str, members: &str) -> Net {
    let setup = service(&format!("net-{tag}"));
    let config = setup.root.join("config");
    fs::create_dir_all(&config).expect("config folder");
    let settings = format!(r#"{{"network":{{{members}}}}}"#);
    fs::write(config.join("settings.json"), settings).expect("settings");
    // With a network stack of its own in the runtime pack a device may have a proxy; nothing here starts it.
    fs::write(setup.root.join("luz-net.exe"), "").expect("network stack");
    network::start(&setup.service, Some("127.0.0.1:0"), log);
    let state = setup.service.network.state();
    let address = state.listening.as_deref().expect("listening");
    let address = address.parse().expect("address");
    Net {
        setup,
        state,
        address,
    }
}

impl Net {
    /// A token made over the pipe, as `luzctl access add` does.
    fn token(&self, name: &str) -> String {
        self.token_with(json!({ "name": name }))
    }

    fn token_with(&self, params: Value) -> String {
        let near = client(&self.setup, "luzctl/0.1.0");
        let added = near.call("access.add", Some(params)).expect("token");
        near.close();
        added["token"].as_str().expect("token").into()
    }
}
