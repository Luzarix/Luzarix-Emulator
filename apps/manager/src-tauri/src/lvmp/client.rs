// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One LVMP connection. Requests are answered in order on this connection (the manager never
//! pipelines), so a call writes its request and reads lines until its response; notifications read on
//! the way are kept for `next_event`.

use std::collections::VecDeque;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::VERSIONS;

/// Windows: all instances of the pipe are busy (another client is connecting).
const ERROR_PIPE_BUSY: i32 = 231;

#[derive(Debug, Clone)]
pub struct LvmpError {
    /// `data.kind` of an LVMP error (`not_supported`, `guest_unavailable`, …) or `transport`.
    pub kind: String,
    pub message: String,
    /// `data.detail` of an LVMP error.
    pub detail: Option<String>,
}

impl LvmpError {
    fn transport(message: impl Into<String>) -> LvmpError {
        LvmpError { kind: "transport".into(), message: message.into(), detail: None }
    }
}

impl fmt::Display for LvmpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.kind)
    }
}

impl std::error::Error for LvmpError {}

pub struct Client {
    reader: BufReader<File>,
    writer: File,
    next_id: u64,
    version: String,
    methods: Vec<String>,
    events: VecDeque<(String, Value)>,
}

impl Client {
    /// Connects to a device's control endpoint (waiting up to `timeout` for it to appear) and opens a
    /// session that receives `events`.
    pub fn connect(endpoint: &str, events: &[&str], timeout: Duration) -> Result<Client, LvmpError> {
        let file = open(endpoint, timeout)?;
        let writer = file.try_clone().map_err(|error| LvmpError::transport(error.to_string()))?;
        let mut client = Client {
            reader: BufReader::new(file),
            writer,
            next_id: 1,
            version: String::new(),
            methods: Vec::new(),
            events: VecDeque::new(),
        };
        let hello = client.call(
            "session.hello",
            json!({ "client": crate::service::CLIENT, "versions": VERSIONS, "events": events }),
        )?;
        client.version = hello["version"].as_str().unwrap_or_default().to_string();
        client.methods = hello["methods"]
            .as_array()
            .map(|list| list.iter().filter_map(|m| m.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        Ok(client)
    }

    /// The negotiated LVMP version.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Whether the server implements `method`.
    pub fn supports(&self, method: &str) -> bool {
        self.methods.iter().any(|name| name == method)
    }

    /// Calls `method` and waits for its result.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, LvmpError> {
        self.call_following(method, params, &mut |_, _| {})
    }

    /// As `call`, handing the notifications that arrive while it waits to `on_event`.
    pub fn call_following(
        &mut self,
        method: &str,
        params: Value,
        on_event: &mut dyn FnMut(&str, &Value),
    ) -> Result<Value, LvmpError> {
        let id = self.next_id;
        self.next_id += 1;
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "request_id": format!("mgr-{}", uuid::Uuid::new_v4().simple()),
            "method": method,
            "params": params,
        });
        let mut line = request.to_string();
        line.push('\n');
        self.writer
            .write_all(line.as_bytes())
            .map_err(|error| LvmpError::transport(error.to_string()))?;
        loop {
            let message = self.read_message()?;
            if let Some(event) = message.get("method").and_then(Value::as_str) {
                on_event(event, &message["params"]);
                self.keep_event(message);
                continue;
            }
            if message["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(LvmpError {
                    kind: error["data"]["kind"].as_str().unwrap_or("internal_error").to_string(),
                    message: error["message"].as_str().unwrap_or("error").to_string(),
                    detail: error["data"]["detail"].as_str().map(str::to_string),
                });
            }
            return Ok(message.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    /// The next notification (blocks until one arrives or the connection ends).
    pub fn next_event(&mut self) -> Result<(String, Value), LvmpError> {
        if let Some(event) = self.events.pop_front() {
            return Ok(event);
        }
        loop {
            let message = self.read_message()?;
            if message.get("method").is_some() {
                self.keep_event(message);
                if let Some(event) = self.events.pop_front() {
                    return Ok(event);
                }
            }
        }
    }

    fn keep_event(&mut self, message: Value) {
        let method = message["method"].as_str().unwrap_or_default().to_string();
        self.events.push_back((method, message.get("params").cloned().unwrap_or(Value::Null)));
    }

    fn read_message(&mut self) -> Result<Value, LvmpError> {
        let mut line = String::new();
        let read = self
            .reader
            .read_line(&mut line)
            .map_err(|error| LvmpError::transport(error.to_string()))?;
        if read == 0 {
            return Err(LvmpError::transport("the device closed its control channel"));
        }
        serde_json::from_str(&line).map_err(|error| LvmpError::transport(format!("bad message: {error}")))
    }
}

fn open(name: &str, timeout: Duration) -> Result<File, LvmpError> {
    let deadline = Instant::now() + timeout;
    loop {
        match OpenOptions::new().read(true).write(true).open(name) {
            Ok(file) => return Ok(file),
            Err(error) => {
                let waiting = error.kind() == ErrorKind::NotFound || error.raw_os_error() == Some(ERROR_PIPE_BUSY);
                if !waiting || Instant::now() >= deadline {
                    return Err(LvmpError::transport(format!("no control channel: {error}")));
                }
                thread::sleep(Duration::from_millis(150));
            }
        }
    }
}
