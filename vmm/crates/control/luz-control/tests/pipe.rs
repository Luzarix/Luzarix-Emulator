// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The named-pipe transport: two clients at once, pipelined requests, an over-long line, events.

#![cfg(windows)]

use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use luz_control::protocol::types::common::Arch;
use luz_control::protocol::types::vm::{BootCompleted, ShutdownParams};
use luz_control::protocol::{ErrorObject, Event, MAX_MESSAGE_BYTES};
use luz_control::server::{MethodTable, Server, ServerInfo, serve_pipe};
use luz_platform::pipe::{PipeReader, PipeStream, PipeWriter};
use serde_json::{Value, json};

struct Client {
    lines: BufReader<PipeReader>,
    writer: PipeWriter,
}

impl Client {
    fn open(name: &str) -> Client {
        let stream = PipeStream::connect(name, Duration::from_secs(10)).expect("connect");
        let (reader, writer) = stream.split().expect("split");
        Client {
            lines: BufReader::new(reader),
            writer,
        }
    }

    fn send(&mut self, message: &Value) {
        let mut line = message.to_string();
        line.push('\n');
        self.writer.write_all(line.as_bytes()).expect("write");
    }

    fn next(&mut self) -> Value {
        let mut line = String::new();
        self.lines.read_line(&mut line).expect("read");
        serde_json::from_str(&line).expect("json line")
    }
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "request_id": format!("p-{id}-{method}"), "method": method, "params": params})
}

/// `vm.shutdown` says that it started, waits for the gate and then a tenth of `timeout_ms`.
fn table(started: mpsc::Sender<()>, gate: Arc<Mutex<()>>) -> MethodTable {
    let mut table = MethodTable::new();
    table.add_params("vm.shutdown", move |params: ShutdownParams| {
        let _ = started.send(());
        drop(gate.lock());
        std::thread::sleep(Duration::from_millis(
            u64::from(params.timeout_ms.unwrap_or(0)) / 10,
        ));
        Ok::<_, ErrorObject>(json!({"waited": params.timeout_ms}))
    });
    table
}

#[test]
fn serves_several_clients_on_a_pipe() {
    let gate = Arc::new(Mutex::new(()));
    let (started, starts) = mpsc::channel();
    let info = ServerInfo::new(
        "luzvm/0.1.0",
        "lvb-x86-64-minimal",
        Arch::X86_64,
        &["vm.boot_completed"],
    );
    let server = Server::new(info, table(started, gate.clone()));
    let name = format!(r"\\.\pipe\luzarix-vm-test-{}", std::process::id());
    serve_pipe(&server, &name).expect("serve");

    let mut first = Client::open(&name);
    let hello = json!({"client": "t", "versions": ["1.11"], "events": ["vm.boot_completed"]});
    first.send(&request(1, "session.hello", hello));
    assert_eq!(first.next()["result"]["version"], "1.11");
    // A slow call and a quick one, pipelined: the quick one answers first.
    first.send(&request(2, "vm.shutdown", json!({"timeout_ms": 3000})));
    first.send(&request(3, "vm.shutdown", json!({"timeout_ms": 1000})));
    assert_eq!(first.next()["id"], 3);
    assert_eq!(first.next()["id"], 2);

    let mut second = Client::open(&name);
    let mut long = vec![b' '; MAX_MESSAGE_BYTES + 10];
    long.push(b'\n');
    second.writer.write_all(&long).expect("write");
    assert_eq!(second.next()["error"]["data"]["kind"], "invalid_request");
    second.send(&request(4, "vm.shutdown", json!({})));
    assert_eq!(
        second.next()["error"]["data"]["kind"],
        "invalid_request",
        "hello first"
    );

    assert_eq!(server.clients(), 2);
    assert_eq!(
        server.notify(Event::VmBootCompleted(BootCompleted { boot_ms: 7 })),
        1
    );
    assert!(server.drain(Duration::from_secs(5)), "the event is written");
    assert_eq!(
        first.next(),
        json!({"jsonrpc": "2.0", "method": "vm.boot_completed", "params": {"boot_ms": 7}})
    );
    // A call in progress keeps the server busy until its reply is written.
    let closed = gate.lock().expect("the gate");
    first.send(&request(5, "vm.shutdown", json!({})));
    for _ in 0..3 {
        starts
            .recv_timeout(Duration::from_secs(10))
            .expect("calls 2, 3 and 5 start");
    }
    assert!(!server.drain(Duration::from_millis(50)));
    drop(closed);
    assert!(server.drain(Duration::from_secs(5)));
    assert_eq!(first.next()["id"], 5);
}
