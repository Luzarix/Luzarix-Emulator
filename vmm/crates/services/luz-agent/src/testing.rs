// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Test doubles: an in-memory duplex link and a scripted guest agent behind it.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::client::Agent;
use crate::error::{AgentError, AgentErrorKind};
use crate::hmac::{hmac_sha256, to_hex};
use crate::link::{Connector, Link};

/// Reads chunks from a channel; an empty chunk or a dropped sender is the end.
pub(crate) struct ChannelReader {
    chunks: Receiver<Vec<u8>>,
    pending: Vec<u8>,
    at: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at == self.pending.len() {
            match self.chunks.recv() {
                Ok(chunk) if !chunk.is_empty() => {
                    self.pending = chunk;
                    self.at = 0;
                }
                _ => return Ok(0),
            }
        }
        let count = buf.len().min(self.pending.len() - self.at);
        buf[..count].copy_from_slice(&self.pending[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

pub(crate) struct ChannelWriter(Sender<Vec<u8>>);

impl Write for ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .send(buf.to_vec())
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A writer that goes away ends the other side's reads, as a closed pipe does.
impl Drop for ChannelWriter {
    fn drop(&mut self) {
        let _ = self.0.send(Vec::new());
    }
}

/// A connected pair: the host's link and the guest's reader and writer.
pub(crate) fn duplex() -> (Link, BufReader<ChannelReader>, ChannelWriter) {
    let (to_guest, from_host) = mpsc::channel();
    let (to_host, from_guest) = mpsc::channel::<Vec<u8>>();
    let waker = to_host.clone();
    let host = Link::new(
        Box::new(ChannelReader {
            chunks: from_guest,
            pending: Vec::new(),
            at: 0,
        }),
        Box::new(ChannelWriter(to_guest)),
        Box::new(move || {
            let _ = waker.send(Vec::new());
        }),
    );
    let guest = BufReader::new(ChannelReader {
        chunks: from_host,
        pending: Vec::new(),
        at: 0,
    });
    (host, guest, ChannelWriter(to_host))
}

/// What the scripted guest does with a request.
pub(crate) enum Reply {
    Result(Value),
    Error(&'static str, &'static str),
    /// First an answer to another id, then the result.
    Stray(Value),
    Silence,
    Hangup,
    /// An empty line.
    Blank,
}

type Script = dyn Fn(&str, &Value) -> Reply + Send + Sync;

/// A guest agent: greets, checks the HMAC with `key`, answers by `script`.
pub(crate) struct Guest {
    pub key: [u8; 32],
    pub opens: AtomicUsize,
    script: Box<Script>,
}

impl Guest {
    pub fn new(
        key: [u8; 32],
        script: impl Fn(&str, &Value) -> Reply + Send + Sync + 'static,
    ) -> Arc<Guest> {
        Arc::new(Guest {
            key,
            opens: AtomicUsize::new(0),
            script: Box::new(script),
        })
    }

    fn serve(&self, mut reader: BufReader<ChannelReader>, mut writer: ChannelWriter) {
        let nonce = [7u8, 1, 2, 3, 4, 5, 6, 8];
        let hello =
            json!({"protocol": "luzarix-agent/1", "version": "1.4.0", "nonce": to_hex(&nonce)});
        let _ = writeln!(writer, "{hello}");
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let auth: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let expected = to_hex(&hmac_sha256(&self.key, &nonce));
        if auth["auth"] != json!(expected) {
            let _ = writeln!(writer, "{}", json!({"ok": false}));
            return;
        }
        let _ = writeln!(writer, "{}", json!({"ok": true}));
        loop {
            line.clear();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let request: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            let id = request["id"].clone();
            let answer =
                match (self.script)(request["method"].as_str().unwrap_or(""), &request["params"]) {
                    Reply::Result(result) => json!({"id": id, "result": result}),
                    Reply::Error(kind, message) => {
                        json!({"id": id, "error": {"kind": kind, "message": message}})
                    }
                    Reply::Stray(result) => {
                        let _ = writeln!(writer, "{}", json!({"id": 99_999, "result": "stray"}));
                        json!({"id": id, "result": result})
                    }
                    Reply::Silence => continue,
                    Reply::Hangup => return,
                    Reply::Blank => {
                        let _ = writeln!(writer);
                        continue;
                    }
                };
            let _ = writeln!(writer, "{answer}");
        }
    }
}

/// Opens a link to a [`Guest`] on its own thread per connection.
pub(crate) struct GuestConnector(pub Arc<Guest>);

impl Connector for GuestConnector {
    fn open(&self, _timeout: Duration) -> io::Result<Link> {
        self.0.opens.fetch_add(1, Ordering::SeqCst);
        let (host, reader, writer) = duplex();
        let guest = Arc::clone(&self.0);
        thread::spawn(move || guest.serve(reader, writer));
        Ok(host)
    }
}

/// A connector whose guest never appears.
pub(crate) struct Absent;

impl Connector for Absent {
    fn open(&self, _timeout: Duration) -> io::Result<Link> {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }
}

type Answer = dyn Fn(&str, &Value) -> Result<Value, AgentError> + Send + Sync;

/// An [`Agent`] answered by a closure, recording every call.
pub(crate) struct FakeAgent {
    pub calls: Mutex<Vec<(String, Value)>>,
    answer: Box<Answer>,
}

impl FakeAgent {
    pub fn new(
        answer: impl Fn(&str, &Value) -> Result<Value, AgentError> + Send + Sync + 'static,
    ) -> Arc<FakeAgent> {
        Arc::new(FakeAgent {
            calls: Mutex::new(Vec::new()),
            answer: Box::new(answer),
        })
    }

    pub fn methods(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|(method, _)| method.clone())
            .collect()
    }
}

impl Agent for FakeAgent {
    fn call(&self, method: &str, params: Value, _timeout: Duration) -> Result<Value, AgentError> {
        self.calls
            .lock()
            .unwrap()
            .push((method.to_string(), params.clone()));
        (self.answer)(method, &params)
    }
}

/// An agent error of `kind`.
pub(crate) fn refused(kind: &str) -> AgentError {
    AgentError::new(AgentErrorKind::from_wire(kind), "x")
}
