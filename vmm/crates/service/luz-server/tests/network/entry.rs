// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Who gets in: the token, the page, the host name, the address.

use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use serde_json::json;

use crate::common::{client, kind, service};
use crate::socket::{connect, dial, enter, refused, upgrade};
use crate::{log, logged, net};

const HOST: &str = "Host: 127.0.0.1\r\n";

#[test]
fn nothing_listens_unless_asked() {
    let setup = service("net-off");
    luz_server::network::start(&setup.service, None, log);
    let pipe = client(&setup, "luzctl/0.1.0");
    let mut access = pipe.call("access.list", None).unwrap();
    // This computer's own, for the user to choose from.
    let network = access["network"].as_object_mut().unwrap();
    network.remove("computer_addresses");
    let off = json!({ "tls": false, "origins": [], "hosts": [] });
    assert_eq!(access, json!({ "network": off, "tokens": [] }));
    drop(pipe);

    // Beyond loopback without TLS: refused before anything is opened.
    let config = setup.root.join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("settings.json"), r#"{"network":{"tls":false}}"#).unwrap();
    luz_server::network::start(&setup.service, Some("192.0.2.1:7440"), log);
    let access = client(&setup, "luzctl/0.1.0")
        .call("access.list", None)
        .unwrap();
    assert!(access["network"]["listening"].is_null());
    let problem = access["network"]["problem"].as_str().unwrap_or_default();
    assert!(problem.contains("uses TLS"), "{problem}");
    assert!(!setup.service.network.listening());
}

#[test]
fn a_token_is_always_needed() {
    let net = net("token", "");
    assert!(net.state.listening.is_some() && !net.state.tls);
    assert!(!net.setup.service.quiet(), "a listening service stays");
    let token = net.token("laptop");
    let started = Instant::now();
    assert_eq!(refused(net.address, "/lea/1", HOST), "401");
    let wrong = format!("{HOST}Authorization: Bearer luz_{}\r\n", "0".repeat(64));
    assert_eq!(refused(net.address, "/lea/1", &wrong), "401");
    assert!(started.elapsed().as_millis() >= 750, "0.25 s, then 0.5 s");
    // Wrong ones do not hold the right one back: these three wait for 1, 2 and 4 s. Compared with them and not with a
    // clock, which says little on a busy computer.
    let (answered, answers) = mpsc::channel();
    let address = net.address;
    for _ in 0..3 {
        let (wrong, answered) = (wrong.clone(), answered.clone());
        thread::spawn(move || answered.send(refused(address, "/lea/1", &wrong)));
    }
    connect(address, &token, "laptop/1.0");
    assert!(
        answers.try_iter().count() < 3,
        "the right token had to wait"
    );

    // Nothing of a token is in the log.
    assert!(logged("signed in as `laptop`") && logged("no valid token"));
    assert!(!logged(&token[4..20]) && !logged("0000000000000000"));
}

#[test]
fn a_removed_token_ends_its_connections() {
    let net = net("removed", "");
    let (laptop, server) = (net.token("laptop"), net.token("server"));
    let mut one = connect(net.address, &laptop, "one/1.0");
    let mut two = connect(net.address, &server, "two/1.0");
    let pipe = client(&net.setup, "luzctl/0.1.0");
    let listed = pipe.call("access.list", None).unwrap();
    assert_eq!(listed["tokens"][0]["name"], "laptop");
    assert_eq!(listed["tokens"][0]["connections"], 1);
    assert!(!listed.to_string().contains(&laptop[4..]));

    let name = Some(json!({ "name": "laptop" }));
    pipe.call("access.remove", name.clone()).unwrap();
    assert_eq!(one.ended(), None);
    assert!(
        two.call("devices.list", None).is_ok(),
        "the other one stays"
    );
    let header = format!("{HOST}Authorization: Bearer {laptop}\r\n");
    assert_eq!(refused(net.address, "/lea/1", &header), "401");
    assert_eq!(kind(pipe.call("access.remove", name)), "not_found");
}

#[test]
fn pages_and_names_of_strangers_are_refused() {
    let net = net(
        "origin",
        r#""origins":["https://panel.example"],"hosts":["pc.example"]"#,
    );
    let token = net.token("panel");
    let bearer = format!("Authorization: Bearer {token}\r\n");
    let status = |headers: &str| refused(net.address, "/lea/1", &format!("{headers}{bearer}"));
    // With the right token: the page and the name are refused for themselves.
    assert_eq!(
        status(&format!("{HOST}Origin: https://other.example\r\n")),
        "403"
    );
    assert_eq!(status(&format!("{HOST}Origin: null\r\n")), "403");
    assert_eq!(status("Host: rebound.example\r\n"), "403");
    assert_eq!(status(""), "403");
    let address = format!("/lea/1?token={token}");
    assert_eq!(refused(net.address, &address, HOST), "400");
    assert_eq!(refused(net.address, "/", HOST), "404");

    // As a browser: the token in a subprotocol, which the answer does not repeat.
    let headers = [
        ("origin", "https://panel.example".to_string()),
        (
            "sec-websocket-protocol",
            format!("lea.1, lea.token.{token}"),
        ),
    ];
    let mut page = upgrade(dial(net.address), net.address, &headers).unwrap();
    assert_eq!(page.response.headers()["sec-websocket-protocol"], "lea.1");
    let answer = format!("{:?}", page.response);
    assert!(!answer.contains(&token), "{answer}");
    page.hello("panel/1.0");
    assert!(page.call("devices.list", None).is_ok());
}

#[test]
fn tokens_are_given_on_the_computer_itself() {
    let net = net("here", "");
    let token = net.token("laptop");
    let mut far = connect(net.address, &token, "far/1.0");
    let name = Some(json!({ "name": "another" }));
    for (method, params) in [
        ("access.list", None),
        ("access.add", name.clone()),
        ("access.remove", Some(json!({ "name": "laptop" }))),
    ] {
        let error = far.call(method, params).unwrap_err();
        assert_eq!(error["data"]["kind"], "not_permitted", "{method}");
        assert_eq!(error["code"], -32013);
    }
    let pipe = client(&net.setup, "luzctl/0.1.0");
    assert_eq!(
        kind(pipe.call("access.add", Some(json!({ "name": "LAPTOP" })))),
        "conflict"
    );
    // Asked twice with one request id: the token is not kept to be answered again.
    let first = pipe.call_once("access.add", name.clone(), "r-secret");
    assert!(first.is_ok());
    assert_eq!(
        kind(pipe.call_once("access.add", name, "r-secret")),
        "conflict"
    );
    drop(enter(net.address, &token));
}
