// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `access` from the command line (ADR 0031): a token is made, printed once, listed by name and removed.
#![cfg(windows)]

mod common;

use std::fs;

use common::{json, luzctl, service};

#[test]
fn the_network_goes_on_and_off() {
    let setup = service("access-network");
    let on = json(
        &setup,
        "access on 127.0.0.1:0 --page https://panel.example --stream-host 192.0.2.40",
    );
    let address = on["listening"].as_str().expect("listens").to_string();
    assert_eq!(on["origins"][0], "https://panel.example");
    assert_eq!(on["stream_hosts"][0], "192.0.2.40");
    let (_, text) = luzctl(&setup, "access list");
    assert!(text.contains(&format!("ws://{address}/lea/1")), "{text}");
    let (code, text) = luzctl(&setup, "access off");
    assert!(code == 0 && text.contains("the network is off"), "{text}");
    assert_eq!(luzctl(&setup, "access on localhost:7440").0, 2);
    assert_eq!(luzctl(&setup, "access on").0, 2);
}

#[test]
fn a_token_is_printed_once() {
    let setup = service("access");
    let (code, text) = luzctl(&setup, "access list");
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("the network is off"), "{text}");
    assert!(text.contains("no tokens"), "{text}");

    let (code, text) = luzctl(&setup, "access add laptop --rights manage");
    assert_eq!(code, 0, "{text}");
    let token = text.lines().next().unwrap_or_default();
    assert!(token.starts_with("luz_") && token.len() == 68, "{text}");
    assert!(text.contains("shown once"), "{text}");

    let listed = json(&setup, "access list");
    assert_eq!(listed["tokens"][0]["name"], "laptop");
    assert_eq!(listed["tokens"][0]["connections"], 0);
    let (_, text) = luzctl(&setup, "access list");
    assert!(text.contains("laptop"), "{text}");
    let kept = fs::read_to_string(setup.root.join("data").join("access").join("tokens.json"))
        .expect("the file of the tokens");
    for shown in [listed.to_string(), text, kept] {
        assert!(!shown.contains(&token[4..]), "the token is shown again");
    }

    assert_eq!(
        luzctl(&setup, "access add Laptop --rights view").0,
        5,
        "the name is taken"
    );
    assert_eq!(luzctl(&setup, "access add -x --rights view").0, 2);
    assert_eq!(luzctl(&setup, "access remove laptop").0, 0);
    assert_eq!(luzctl(&setup, "access remove laptop").0, 4);
    assert_eq!(luzctl(&setup, "access").0, 2);
}

#[test]
fn a_token_with_less() {
    let setup = service("access-rights");
    let made = json(&setup, "devices create Wall --image android-17-x86_64-luz");
    // Not in a terminal nobody can be asked.
    let (code, text) = luzctl(&setup, "access add screen");
    assert!(code == 2 && text.contains("--rights view"), "{text}");
    assert_eq!(luzctl(&setup, "access add screen --rights owner").0, 2);
    assert_eq!(
        luzctl(&setup, "access add screen --rights view --device Nobody").0,
        4
    );
    assert_eq!(
        luzctl(&setup, "access add screen --rights manage --device Wall").0,
        2
    );

    let added = json(&setup, "access add screen --rights view --device wall");
    assert_eq!(added["devices"], serde_json::json!([made["id"]]));
    let (code, text) = luzctl(&setup, "access add worker --rights control");
    assert!(code == 0 && text.contains("start and stop them"), "{text}");
    let (_, text) = luzctl(&setup, "access list");
    let row = |name: &str| {
        text.lines()
            .find(|line| line.starts_with(name))
            .unwrap_or_default()
    };
    assert!(
        row("screen").contains("view") && row("screen").contains("Wall"),
        "{text}"
    );
    assert!(
        row("worker").contains("control") && row("worker").contains("all"),
        "{text}"
    );
}
