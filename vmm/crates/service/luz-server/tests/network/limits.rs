// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The limits: sizes, connections, time.

use std::io::Read;
use std::time::{Duration, Instant};

use tungstenite::Message;
use tungstenite::protocol::frame::coding::CloseCode;

use crate::net;
use crate::socket::{UPGRADE, answer, connect, dial, enter};

const MESSAGE: usize = 4 * 1024 * 1024;

#[test]
fn a_message_has_a_size() {
    let net = net("size", "");
    let token = net.token("laptop");
    let mut far = connect(net.address, &token, "far/1.0");
    // As long as it may be: read as a whole, and it is no JSON.
    far.socket.send(Message::text("x".repeat(MESSAGE))).unwrap();
    let error = far.wait(|message| message["id"].is_null());
    assert_eq!(error["error"]["data"]["kind"], "parse_error");
    let _ = far.socket.send(Message::text("x".repeat(MESSAGE + 1)));
    assert_eq!(far.ended(), Some(CloseCode::Size));

    let mut far = connect(net.address, &token, "far/1.0");
    far.socket.send(Message::binary(vec![1, 2, 3])).unwrap();
    assert_eq!(far.ended(), Some(CloseCode::Protocol));

    let long = format!(
        "GET /lea/1 HTTP/1.1\r\n{UPGRADE}X: {}\r\n\r\n",
        "x".repeat(20_000)
    );
    assert!(answer(net.address, long.as_bytes()).starts_with("HTTP/1.1 431 "));
}

#[test]
fn little_comes_in_before_hello() {
    let net = net("before", "");
    let token = net.token("laptop");
    let mut far = enter(net.address, &token);
    far.send("devices.list", None, None);
    let error = far.wait(|message| message["id"] == 1);
    assert_eq!(error["error"]["data"]["kind"], "invalid_request");
    let _ = far.socket.send(Message::text("x".repeat(100_000)));
    assert_eq!(far.ended(), Some(CloseCode::Policy));
}

#[test]
fn a_flood_does_not_reach_those_who_are_in() {
    let net = net("flood", "");
    let token = net.token("laptop");
    let mut far = connect(net.address, &token, "far/1.0");
    // 40 connections that say nothing: 8 get a place, the others are closed at once.
    let started = Instant::now();
    let mut sockets: Vec<_> = (0..40).map(|_| dial(net.address)).collect();
    let mut closed = 0;
    for socket in &mut sockets {
        socket
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let mut byte = [0];
        // A closed connection reads as its end or as a reset; one that waits for us as a timeout.
        match socket.read(&mut byte) {
            Ok(_) => closed += 1,
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => closed += 1,
        }
    }
    assert_eq!(closed, 32);
    assert!(far.call("devices.list", None).is_ok());

    // The silent ones lose their places after 10 s; then there is room again.
    for socket in &mut sockets {
        socket
            .set_read_timeout(Some(Duration::from_secs(15)))
            .unwrap();
        assert!(!matches!(socket.read(&mut [0]), Ok(1)));
    }
    let took = started.elapsed();
    assert!((8..15).contains(&took.as_secs()), "{took:?}");
    connect(net.address, &token, "again/1.0");
}

#[test]
fn hello_comes_in_time() {
    let net = net("silent", "");
    let token = net.token("laptop");
    let started = Instant::now();
    let mut far = enter(net.address, &token);
    assert_eq!(far.ended(), Some(CloseCode::Policy));
    let took = started.elapsed();
    assert!((9..15).contains(&took.as_secs()), "{took:?}");
}
