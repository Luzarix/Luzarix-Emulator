// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use super::*;

const UPGRADE: &str = "Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
                       Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

fn rules(loopback: bool) -> Rules {
    Rules {
        loopback,
        origins: vec!["https://panel.example".into()],
        hosts: vec!["pc.example".into()],
    }
}

fn ask(path: &str, headers: &str, loopback: bool) -> Result<Asked, Refusal> {
    let head = format!("GET {path} HTTP/1.1\r\n{UPGRADE}{headers}\r\n");
    check(head.as_bytes(), &rules(loopback))
}

fn status(path: &str, headers: &str, loopback: bool) -> u16 {
    ask(path, headers, loopback)
        .err()
        .map_or(101, |refusal| refusal.0)
}

#[test]
fn the_address() {
    let host = "Host: 127.0.0.1:7440\r\n";
    assert_eq!(status("/lea/1", host, true), 101);
    assert_eq!(status("/", host, true), 404);
    assert_eq!(status("/lea/1/", host, true), 404);
    assert_eq!(status("http://127.0.0.1/lea/1", host, true), 404);
    assert_eq!(status("/lea/1?token=luz_abc", host, true), 400);
    assert_eq!(status("/lea/1?", host, true), 400);
}

#[test]
fn the_host() {
    let host = |value: &str, loopback| status("/lea/1", &format!("Host: {value}\r\n"), loopback);
    for value in [
        "localhost:7440",
        "LOCALHOST",
        "127.0.0.1",
        "[::1]:7440",
        "pc.example:7440",
    ] {
        assert_eq!(host(value, true), 101, "{value}");
        assert_eq!(host(value, false), 101, "{value}");
    }
    assert_eq!(host("192.0.2.1:7440", true), 403);
    assert_eq!(host("192.0.2.1:7440", false), 101);
    for value in [
        "rebound.example",
        "localhost.rebound.example",
        "pc.example.rebound.example",
        "127.0.0.1.rebound.example",
        "",
        "127.0.0.1:x",
        "[::1",
        "a@127.0.0.1",
    ] {
        assert_eq!(host(value, true), 403, "{value}");
        assert_eq!(host(value, false), 403, "{value}");
    }
    assert_eq!(status("/lea/1", "", true), 403, "no host at all");
    let twice = "Host: 127.0.0.1\r\nHost: rebound.example\r\n";
    assert_eq!(status("/lea/1", twice, true), 400);
}

#[test]
fn the_origin() {
    let origin = |value: &str| {
        status(
            "/lea/1",
            &format!("Host: localhost\r\nOrigin: {value}\r\n"),
            true,
        )
    };
    assert_eq!(origin("https://panel.example"), 101);
    for value in [
        "null",
        "",
        "http://panel.example",
        "https://panel.example:8443",
        "https://panel.example.other.example",
        "https://other.example",
        "http://localhost",
    ] {
        assert_eq!(origin(value), 403, "{value}");
    }
}

#[test]
fn the_token() {
    let token = |headers: &str| ask("/lea/1", &format!("Host: localhost\r\n{headers}"), true);
    let header = token("Authorization: Bearer luz_abc\r\n").ok().unwrap();
    assert_eq!(header.token.as_deref(), Some("luz_abc"));
    let browser = token("Sec-WebSocket-Protocol: lea.1, lea.token.luz_abc\r\n");
    let browser = browser.ok().unwrap();
    assert_eq!(browser.token.as_deref(), Some("luz_abc"));
    let chosen = &browser.response.headers()["sec-websocket-protocol"];
    assert_eq!(chosen, "lea.1", "the answer does not repeat the token");
    assert!(token("").ok().unwrap().token.is_none());
    assert!(
        token("Authorization: Basic abc\r\n")
            .ok()
            .unwrap()
            .token
            .is_none()
    );
    for headers in [
        "Sec-WebSocket-Protocol: lea.token.luz_abc\r\n",
        "Authorization: Bearer a\r\nAuthorization: Bearer b\r\n",
        "Authorization: Bearer a\r\nSec-WebSocket-Protocol: lea.1, lea.token.b\r\n",
    ] {
        assert_eq!(
            token(headers).err().map(|refusal| refusal.0),
            Some(400),
            "{headers}"
        );
    }
}

#[test]
fn other_requests() {
    let rules = rules(true);
    let status = |head: &str| {
        check(head.as_bytes(), &rules)
            .err()
            .map(|refusal| refusal.0)
    };
    assert_eq!(
        status("GET /lea/1 HTTP/1.1\r\nHost: localhost\r\n\r\n"),
        Some(400)
    );
    assert_eq!(
        status("POST /lea/1 HTTP/1.1\r\nHost: localhost\r\n\r\n"),
        Some(400)
    );
    assert_eq!(status("\u{16}\u{3}\u{1}\r\n\r\n"), Some(400));
    assert!(
        UNAUTHORIZED
            .answer()
            .contains("WWW-Authenticate: Bearer\r\n")
    );
}
