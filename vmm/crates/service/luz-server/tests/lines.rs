// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Lines on the service's pipe that no client sends: the connection goes on after one that is too long.
#![cfg(windows)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use common::service;
use luz_api::transport::MAX_MESSAGE_BYTES;
use luz_platform::pipe::PipeStream;
use serde_json::{Value, json};

#[test]
fn a_line_too_long_is_refused_and_the_next_one_answered() {
    let setup = service("long-line");
    let stream = PipeStream::connect(&setup.endpoint, Duration::from_secs(20)).expect("the pipe");
    let (reader, mut writer) = stream.split().expect("two halves");
    let sending = std::thread::spawn(move || {
        let hello = json!({"jsonrpc": "2.0", "id": 1, "method": "session.hello",
            "params": {"versions": ["1.9"], "client": "test/1"}});
        writer.write_all(&vec![b'x'; MAX_MESSAGE_BYTES + 1])?;
        writer.write_all(format!("\n{hello}\n").as_bytes())?;
        Ok::<_, std::io::Error>(writer)
    });
    let mut lines = BufReader::new(reader).lines();
    let mut answer = || -> Value {
        let line = lines.next().expect("a line").expect("text");
        serde_json::from_str(&line).expect("JSON")
    };
    assert_eq!(answer()["error"]["data"]["kind"], "invalid_request");
    assert_eq!(answer()["result"]["version"], "1.9");
    drop(sending.join().expect("the writer").expect("written"));
}
