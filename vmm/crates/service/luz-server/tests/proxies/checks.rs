// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Checks and rotations. The fake runtime answers by the name of the host (`luz_runner::fake`).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use serde_json::json;

use crate::common::{WAIT, client};
use crate::{add, heard, listener, proxied, proxies, refusal};

#[test]
fn a_check_is_kept_until_the_address_changes() {
    let setup = proxied("proxy-check");
    let client = listener(&setup);
    let id = add(&client, "socks5://ok.example:1080");
    assert!(heard(&client));
    let check = |params| client.call("proxies.check", Some(params));
    let found = check(json!({ "proxy": id })).unwrap();
    assert!(found["ok"] == true && found["udp"] == true && found["exit_ip"] == "203.0.113.9");
    assert!(heard(&client));
    assert_eq!(proxies(&client)[0]["last_check"], found);
    let update = |params| client.call("proxies.update", Some(params)).unwrap();
    assert_eq!(
        update(json!({ "proxy": id, "name": "N" }))["last_check"],
        found
    );
    let moved = update(json!({ "proxy": id, "url": "socks5://down.example:1080" }));
    assert!(moved.get("last_check").is_none());
    // One that does not work is a result.
    let found = check(json!({ "proxy": id })).unwrap();
    assert!(found["ok"] == false && found["error"].as_str().unwrap().contains("does not answer"));

    let other = check(json!({ "url": "http://ok.example:80" })).unwrap();
    assert!(other["ok"] == true && other["udp"] == false);
    assert_eq!(proxies(&client).len(), 1, "nothing is kept of it");
    let old = refusal(check(json!({ "url": "http://old.example:80" })));
    assert_eq!(old, ("not_supported".into(), "runtime".into()));
    assert_eq!(refusal(check(json!({}))).0, "invalid_params");
    let both = json!({ "proxy": id, "url": "http://ok.example:80" });
    assert_eq!(refusal(check(both)).0, "invalid_params");
    assert_eq!(refusal(check(json!({ "url": "https://h:1" }))).1, "url");
}

#[test]
fn checks_know_the_place_of_an_exit_and_how_long_it_lasts() {
    let setup = proxied("proxy-exit");
    let client = client(&setup, "test/1.0");
    let check = |params| client.call("proxies.check", Some(params));
    let id = add(&client, "socks5://ok.example:1080");
    let first = check(json!({ "proxy": id })).unwrap();
    assert!(first["city"] == "Amsterdam" && first["system"] == "linux");
    assert_eq!(first["time_zone"], "Europe/Amsterdam");
    // The fake leaves out what it is told to be known: the list has it.
    let again = check(json!({ "proxy": id })).unwrap();
    assert!(again["city"] == "Amsterdam" && again["network"] == first["network"]);
    assert!(again.get("exit_lasts_s").is_none());
    let service = "https://ip.example/";
    let other = check(json!({ "proxy": id, "service": service })).unwrap();
    assert_eq!(other["exit_ip"], "203.0.113.10", "the named one was asked");
    for service in [
        "http://ip.example/",
        "https://",
        "https://u:p@ip.example/",
        "ip.example",
    ] {
        let refused = refusal(check(json!({ "proxy": id, "service": service })));
        assert_eq!(refused, ("invalid_params".into(), "service".into()));
    }

    let id = add(&client, "socks5://moves.example:1080");
    for seen in [None, None, Some(0)] {
        let found = check(json!({ "proxy": id })).unwrap();
        assert_eq!(found["exit_lasts_s"].as_u64(), seen, "{found}");
    }
}

#[test]
fn eight_checks_run_at_once_and_the_others_wait() {
    let setup = proxied("proxy-eight");
    let client = client(&setup, "test/1.0");
    let params = vec![json!({ "url": "http://busy.example:80" }); 20];
    let mut answers = Vec::new();
    client.call_each("proxies.check", &params, (20, WAIT), &mut |_, found| {
        answers.push(found.unwrap()["latency_ms"].as_u64().unwrap());
    });
    // The fake answers how many ran with it.
    assert_eq!(answers.len(), 20);
    assert!(
        answers.iter().all(|n| *n <= 8) && answers.iter().any(|n| *n > 1),
        "{answers:?}"
    );
}

/// A rotation link on loopback that answers `status` once.
fn link(status: &'static str) -> String {
    let (open, gate) = mpsc::channel();
    open.send(()).unwrap();
    link_behind(gate, status)
}

/// As `link`, but its answer waits for a word through `gate`.
fn link_behind(gate: Receiver<()>, status: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/rotate?key=k3y", listener.local_addr().unwrap());
    thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let _ = socket.read(&mut [0; 1024]).unwrap();
        gate.recv().unwrap();
        let answer = format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n");
        socket.write_all(answer.as_bytes()).unwrap();
    });
    url
}

#[test]
fn a_rotation_opens_the_link_and_checks() {
    let setup = proxied("proxy-rotate");
    let client = listener(&setup);
    let id = add(&client, "http://ok.example:80");
    let rotate = |id: &str| client.call("proxies.rotate", Some(json!({ "proxy": id })));
    assert_eq!(
        refusal(rotate(&id)),
        ("not_supported".into(), "rotate_url".into())
    );
    let set = |id: &str, link: String| {
        let change = json!({ "proxy": id, "rotate_url": link });
        client.call("proxies.update", Some(change)).unwrap()
    };
    set(&id, link("200 OK"));
    let found = rotate(&id).unwrap();
    assert_eq!(found["ok"], true);
    assert_eq!(proxies(&client)[0]["last_check"], found);
    set(&id, link("503 Busy"));
    let failed = rotate(&id).unwrap_err();
    assert!(
        failed.message.contains("503") && !failed.message.contains("k3y"),
        "{}",
        failed.message
    );
    assert_eq!(
        refusal(Err(failed)),
        ("resource".into(), "rotate_url".into())
    );
}

#[test]
fn a_slow_call_holds_no_other_of_its_client() {
    let setup = proxied("proxy-shared");
    let client = client(&setup, "test/1.0");
    let id = add(&client, "http://ok.example:80");
    let (open, gate) = mpsc::channel();
    let change = json!({ "proxy": id, "rotate_url": link_behind(gate, "200 OK") });
    client.call("proxies.update", Some(change)).unwrap();
    thread::scope(|scope| {
        let slow = scope.spawn(|| client.call("proxies.rotate", Some(json!({ "proxy": id }))));
        client.call("service.info", None).unwrap();
        assert!(!slow.is_finished(), "the link has not answered yet");
        open.send(()).unwrap();
        assert_eq!(slow.join().unwrap().unwrap()["ok"], true);
    });
}
