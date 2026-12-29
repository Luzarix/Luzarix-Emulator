// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A small LVMP client over the device's pipe: calls one at a time, keeps the events that came.

use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use luz_platform::pipe::{PipeReader, PipeStream, PipeWriter};
use serde_json::{Value, json};

pub struct Client {
    lines: BufReader<PipeReader>,
    writer: PipeWriter,
    next_id: u64,
    pub events: Vec<Value>,
}

impl Client {
    /// Connects and says hello with every event of the runtime.
    pub fn open(endpoint: &str, events: &[&str]) -> Client {
        let stream =
            PipeStream::connect(endpoint, Duration::from_secs(20)).expect("the LVMP endpoint");
        let (reader, writer) = stream.split().expect("split");
        let mut client = Client {
            lines: BufReader::new(reader),
            writer,
            next_id: 0,
            events: Vec::new(),
        };
        let hello = client.call(
            "session.hello",
            json!({"client": "test", "versions": ["1.11"], "events": events}),
        );
        assert_eq!(hello["result"]["version"], "1.11", "{hello}");
        client
    }

    /// One call; the whole reply.
    pub fn call(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let request = json!({"jsonrpc": "2.0", "id": id, "request_id": format!("run-{}-{id}", std::process::id()),
            "method": method, "params": params});
        self.writer
            .write_all(format!("{request}\n").as_bytes())
            .expect("write");
        loop {
            let message = self.read().expect("a reply");
            if message["id"] == json!(id) {
                return message;
            }
            self.events.push(message);
        }
    }

    /// One call that must succeed; its result.
    pub fn result(&mut self, method: &str, params: Value) -> Value {
        let reply = self.call(method, params);
        assert!(reply.get("error").is_none(), "{method}: {reply}");
        reply["result"].clone()
    }

    /// The next message, or `None` when the runtime closed the pipe.
    fn read(&mut self) -> Option<Value> {
        let mut line = String::new();
        match self.lines.read_line(&mut line) {
            Ok(count) if count > 0 => Some(serde_json::from_str(&line).expect("a JSON line")),
            _ => None,
        }
    }

    /// Waits for the event `name`; its parameters.
    pub fn wait(&mut self, name: &str, accept: impl Fn(&Value) -> bool) -> Value {
        loop {
            if let Some(at) = self
                .events
                .iter()
                .position(|event| event["method"] == name && accept(&event["params"]))
            {
                return self.events.remove(at)["params"].clone();
            }
            let message = self
                .read()
                .unwrap_or_else(|| panic!("no {name} before the end"));
            self.events.push(message);
        }
    }
}
