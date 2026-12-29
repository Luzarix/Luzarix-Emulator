// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `access.set_network`: on, elsewhere and off while the service runs.

use std::fs;
use std::net::{SocketAddr, TcpListener, TcpStream};

use luz_server::network;
use serde_json::{Value, json};

use crate::common::{Setup, client, kind, service};
use crate::socket::{connect, refused};
use crate::{log, net};

const HOST: &str = "Host: 127.0.0.1\r\n";

fn set(setup: &Setup, params: Value) -> Result<Value, luz_api_client::RpcError> {
    client(setup, "manager/0.1.0").call("access.set_network", Some(params))
}

fn address(network: &Value) -> SocketAddr {
    let listening = network["listening"].as_str().expect("listening");
    listening.parse().expect("address")
}

fn saved(setup: &Setup) -> Value {
    let text = fs::read_to_string(setup.root.join("config").join("settings.json"));
    serde_json::from_str(&text.expect("the settings")).expect("JSON")
}

#[test]
fn on_and_off_while_the_service_runs() {
    let setup = service("net-switch");
    network::start(&setup.service, None, log);
    fs::create_dir_all(setup.root.join("config")).unwrap();
    let file = setup.root.join("config").join("settings.json");
    fs::write(&file, r#"{"python":"py"}"#).unwrap();

    let on = set(
        &setup,
        json!({ "listen": "127.0.0.1:0", "hosts": ["PC.example"] }),
    )
    .unwrap();
    let there = address(&on);
    assert_eq!(on["hosts"], json!(["pc.example"]));
    let kept =
        json!({ "python": "py", "network": { "listen": "127.0.0.1:0", "hosts": ["PC.example"] } });
    assert_eq!(saved(&setup), kept, "the other members stay");
    let token = client(&setup, "luzctl/0.1.0")
        .call("access.add", Some(json!({ "name": "laptop" })))
        .unwrap();
    let mut far = connect(there, token["token"].as_str().unwrap(), "laptop/1.0");
    assert!(!setup.service.quiet());

    let off = set(&setup, json!({ "listen": null })).unwrap();
    assert!(off["listening"].is_null() && off["problem"].is_null());
    assert_eq!(far.ended(), None, "its connection ended");
    assert!(TcpStream::connect(there).is_err(), "nobody listens");
    assert_eq!(saved(&setup), json!({ "python": "py" }));
}

#[test]
fn what_cannot_be_leaves_what_was() {
    let net = net("switch-back", "");
    let setup = &net.setup;
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap().to_string();

    let refusal = set(setup, json!({ "listen": taken }));
    let message = refusal.as_ref().unwrap_err().message.clone();
    assert!(message.contains(&taken), "{message}");
    assert_eq!(kind(refusal), "resource");
    let wrong = json!({ "listen": "192.0.2.1:7440", "tls": false });
    assert_eq!(kind(set(setup, wrong)), "invalid_params");
    assert_eq!(saved(setup), json!({ "network": {} }), "nothing was kept");
    let now = setup.service.network.state().listening.expect("listening");
    assert_eq!(refused(now.parse().unwrap(), "/lea/1", HOST), "401");

    // The same port with another page: the port is free again at once.
    let port = TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = port.local_addr().unwrap().to_string();
    drop(port);
    let first = set(setup, json!({ "listen": listen })).unwrap();
    let token = net.token("laptop");
    let _far = connect(address(&first), &token, "laptop/1.0");
    let page = json!({ "listen": listen, "origins": ["https://panel.example"] });
    let second = set(setup, page).unwrap();
    assert_eq!(second["listening"], listen);
    assert_eq!(second["origins"], json!(["https://panel.example"]));
    connect(address(&second), &token, "laptop/1.0");
}
