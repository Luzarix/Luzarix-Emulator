// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A JSON-RPC 2.0 connection of JSON lines (the envelope of `lea/1` and LVMP): calls from any thread, matched
//! by `id`; notifications go to a handler. A reader thread owns the reading half; the end of the connection
//! reaches the handler as `None`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use luz_platform::pipe::{PipeReader, PipeStream, PipeWriter};
use serde_json::{Value, json};

/// Receives `Some((event, params))` per notification and `None` once when the connection ends.
pub type EventHandler = Box<dyn Fn(Option<(String, Value)>) + Send>;

type Pending = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

/// A failed call: the server's error, or `transport` / `timeout` on this side.
#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    /// `data.kind` of the server's error, `transport` or `timeout`.
    pub kind: String,
    pub message: String,
    /// The whole `error` member when the server answered with one.
    pub error: Option<Value>,
}

impl RpcError {
    pub fn transport(message: impl Into<String>) -> RpcError {
        RpcError {
            kind: "transport".into(),
            message: message.into(),
            error: None,
        }
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.kind)
    }
}

impl std::error::Error for RpcError {}

pub struct Connection {
    writer: Mutex<PipeWriter>,
    pending: Pending,
    next_id: AtomicU64,
    /// Prefix of generated `request_id`s, unique to this connection (`luzctl-1f2c-18d2a…`): servers keep the
    /// answers of recent ids, so a counter that starts again in every process would get another one's answer.
    tag: String,
}

impl Connection {
    /// Opens `endpoint`, waiting up to `timeout` for it.
    pub fn open(
        endpoint: &str,
        timeout: Duration,
        tag: &str,
        on_event: EventHandler,
    ) -> Result<Connection, RpcError> {
        let stream = PipeStream::connect(endpoint, timeout)
            .map_err(|e| RpcError::transport(e.to_string()))?;
        Connection::over(stream, tag, on_event)
    }

    /// The connection on a pipe that is open already.
    pub(crate) fn over(
        stream: PipeStream,
        tag: &str,
        on_event: EventHandler,
    ) -> Result<Connection, RpcError> {
        let (reader, writer) = stream
            .split()
            .map_err(|e| RpcError::transport(e.to_string()))?;
        let pending: Pending = Arc::default();
        let reader_pending = pending.clone();
        thread::Builder::new()
            .name("rpc-reader".into())
            .spawn(move || read_loop(reader, &reader_pending, &on_event))
            .map_err(|e| RpcError::transport(e.to_string()))?;
        Ok(Connection {
            writer: Mutex::new(writer),
            pending,
            next_id: AtomicU64::new(1),
            tag: unique_tag(tag),
        })
    }

    /// Calls `method` and waits up to `timeout` for its result.
    pub fn call(
        &self,
        method: &str,
        params: Option<Value>,
        request_id: Option<&str>,
        timeout: Duration,
    ) -> Result<Value, RpcError> {
        let response = self.request(method, params, request_id, timeout)?;
        if let Some(error) = response.get("error") {
            return Err(RpcError {
                kind: error["data"]["kind"]
                    .as_str()
                    .unwrap_or("internal_error")
                    .into(),
                message: error["message"].as_str().unwrap_or("error").into(),
                error: Some(error.clone()),
            });
        }
        Ok(response.get("result").cloned().unwrap_or(Value::Null))
    }

    /// Sends one request and returns the whole response.
    pub fn request(
        &self,
        method: &str,
        params: Option<Value>,
        request_id: Option<&str>,
        timeout: Duration,
    ) -> Result<Value, RpcError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "request_id": request_id.map_or_else(|| format!("{}-{id}", self.tag), str::to_string),
            "method": method,
        });
        if let Some(params) = params {
            request["params"] = params;
        }
        let (sender, receiver) = mpsc::channel();
        self.pending
            .lock()
            .map_err(|_| RpcError::transport("lock"))?
            .insert(id, sender);
        let mut line = request.to_string();
        line.push('\n');
        let written = self
            .writer
            .lock()
            .map_err(|_| RpcError::transport("lock"))?
            .write_all(line.as_bytes());
        if let Err(error) = written {
            self.forget(id);
            return Err(RpcError::transport(error.to_string()));
        }
        let answer = receiver.recv_timeout(timeout);
        self.forget(id);
        answer.map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => RpcError {
                kind: "timeout".into(),
                message: format!("{method}: no answer in {} ms", timeout.as_millis()),
                error: None,
            },
            mpsc::RecvTimeoutError::Disconnected => RpcError::transport("the connection ended"),
        })
    }

    fn forget(&self, id: u64) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.remove(&id);
        }
    }

    /// Ends the connection; the reader thread reports the end.
    pub fn close(&self) {
        if let Ok(writer) = self.writer.lock() {
            writer.close();
        }
    }
}

/// `tag-<process id>-<nanoseconds since the epoch>`.
fn unique_tag(tag: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{tag}-{:x}-{nanos:x}", std::process::id())
}

fn read_loop(reader: PipeReader, pending: &Pending, on_event: &EventHandler) {
    let mut lines = BufReader::new(reader);
    let mut line = String::new();
    loop {
        line.clear();
        match lines.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match message.get("id").and_then(Value::as_u64) {
            Some(id) => {
                let sender = pending.lock().ok().and_then(|mut p| p.remove(&id));
                if let Some(sender) = sender {
                    let _ = sender.send(message);
                }
            }
            None => {
                if let Some(event) = message.get("method").and_then(Value::as_str) {
                    let params = message.get("params").cloned().unwrap_or(Value::Null);
                    on_event(Some((event.to_string(), params)));
                }
            }
        }
    }
    if let Ok(mut pending) = pending.lock() {
        pending.clear();
    }
    on_event(None);
}
