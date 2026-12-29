// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `proxies` and `--proxy` from the command line (ADR 0049): the list is filled, used and checked, and a password that
//! went in never comes out.
#![cfg(windows)]

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use common::{Setup, json, luzctl, service, service_with};

/// Runs `luzctl` with `input` on its stdin.
fn with_stdin(setup: &Setup, args: &str, input: &str) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_luzctl"))
        .args(args.split(' '))
        .env("LUZD_ENDPOINT", &setup.endpoint)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("luzctl runs");
    let mut stdin = child.stdin.take().expect("stdin");
    stdin.write_all(input.as_bytes()).expect("input");
    drop(stdin);
    let output = child.wait_with_output().expect("luzctl ends");
    let said = [output.stdout, output.stderr].concat();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&said).trim().to_string(),
    )
}

#[test]
fn the_list() {
    let setup = service("proxies");
    let (code, text) = luzctl(&setup, "proxies");
    assert!(code == 0 && text.contains("no proxies"), "{text}");

    let (code, text) = with_stdin(
        &setup,
        "proxies add - --name Berlin --rotate-url https://provider.example/r?key=topsecret",
        "socks5://user:topsecret@192.0.2.10:1080\n",
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("socks5://user@192.0.2.10:1080"), "{text}");
    assert!(!text.contains("topsecret"), "{text}");

    let file = setup.root.join("list.txt");
    let lines = "\u{feff}# from the provider\r\nold.example:8080:user:topsecret\r\n\r\nuser:topsecret@192.0.2.10:1080\r\nnonsense topsecret\r\n";
    std::fs::write(&file, lines).expect("the file");
    let import = format!("proxies import {} --kind socks5", file.display());
    let (code, text) = luzctl(&setup, &import);
    assert_eq!(code, 0, "{text}");
    let said: Vec<&str> = text.lines().collect();
    assert_eq!(said[0], "added 1", "{text}");
    assert_eq!(said[1], "line 4: it is in the list already", "{text}");
    assert!(said[2].starts_with("line 5: "), "{text}");
    assert!(!text.contains("topsecret"), "{text}");

    let (_, text) = luzctl(&setup, "proxies list");
    assert!(
        text.contains("Berlin") && text.contains("not checked"),
        "{text}"
    );
    let listed = json(&setup, "proxies").to_string();
    assert!(!listed.contains("topsecret"), "{listed}");

    for (args, expected) in [
        ("proxies add ftp://192.0.2.1:21", 2),
        ("proxies update berlin --name Hamburg", 0),
        ("proxies update Berlin --name Again", 4),
        ("proxies delete old.example:8080", 0),
        ("proxies rotate old.example:8080", 4),
        ("proxies import nothing.txt", 2),
    ] {
        let (code, text) = luzctl(&setup, args);
        assert_eq!(code, expected, "{args}: {text}");
    }
    // An address in the place of a name is not repeated: it holds a password.
    let (code, text) = luzctl(&setup, "proxies rotate 192.0.2.9:80:user:topsecret");
    assert!(code == 4 && !text.contains("topsecret"), "{text}");
}

#[test]
fn checks() {
    let setup = service("proxies-check");
    json(&setup, "proxies add http://192.0.2.10:3128 --name Good");
    let (code, text) = luzctl(&setup, "proxies check good");
    assert!(code == 0 && text.contains("works"), "{text}");
    let (code, text) = luzctl(&setup, "proxies check http://down.example:3128");
    assert!(code == 1 && text.contains("does not work"), "{text}");
    assert_eq!(luzctl(&setup, "proxies check --all").0, 0);
    json(&setup, "proxies add http://down.example:3128 --name Bad");
    let (code, text) = luzctl(&setup, "proxies check --all");
    assert!(code == 1 && text.contains("works,"), "{text}");
    assert!(text.contains("does not work"), "{text}");
    assert!(!text.contains("not checked"), "{text}");
}

#[test]
fn a_proxy_for_a_device() {
    // The network stack of the runtime pack: without it no device has a proxy.
    let setup = service_with("proxies-device", |_, settings| {
        std::fs::write(settings.runtime_dir.join("luz-net.exe"), b"").expect("the pack");
    });
    let berlin = json(
        &setup,
        "proxies add socks5://u:p@192.0.2.10:1080 --name Berlin",
    );
    let create = "devices create Phone --image android-17-x86_64-luz";
    let phone = json(&setup, &format!("{create} --proxy berlin"));
    assert_eq!(phone["config"]["network"]["proxy_id"], berlin["id"]);
    let (_, text) = luzctl(&setup, "device Phone info");
    assert!(text.contains("wifi, proxy "), "{text}");
    let (_, text) = luzctl(&setup, "proxies");
    let row = text.lines().nth(1).unwrap_or_default();
    assert!(row.contains("192.0.2.10:1080  -     1 "), "{text}");

    let own = json(
        &setup,
        "devices edit Phone --proxy http://u:p@192.0.2.11:3128",
    );
    assert_eq!(
        own["config"]["network"]["proxy"],
        "http://u:p@192.0.2.11:3128"
    );
    assert!(own["config"]["network"]["proxy_id"].is_null());
    let (_, text) = luzctl(&setup, "device Phone info");
    assert!(text.contains("a proxy of its own"), "{text}");
    assert!(!text.contains("192.0.2.11"), "{text}");

    let none = json(&setup, "devices edit Phone --proxy none");
    assert_eq!(
        none["config"]["network"],
        serde_json::json!({ "mode": "wifi" })
    );
    let (code, text) = luzctl(&setup, &format!("{create}2 --proxy Hamburg"));
    assert_eq!(code, 4, "{text}");
    assert_eq!(luzctl(&setup, "proxies delete Berlin").0, 0);
}
