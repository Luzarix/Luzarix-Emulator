// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The session with `luzarix-agent` over host-initiated vsock 9900 (ADR 0003, protocol `luzarix-agent/1`).
//!
//! The agent greets with a nonce, the host answers HMAC-SHA256(key, nonce), then JSON lines
//! `{"id", "method", "params"}` → `{"id", "result" | "error"}`. One session at a time; a call opens it when there
//! is none, and a session that ends is opened again by the next call.

use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::error::{AgentError, AgentErrorKind};
use crate::hmac::{from_hex, hmac_sha256, to_hex};
use crate::key::AgentKey;
use crate::link::{Closer, Connector, LineError, Lines};
use crate::signal::Signal;

/// The guest's vsock port of the agent.
pub const AGENT_PORT: u32 = 9900;
/// Its port for files the host sends (ADR 0032): a transfer has a session of its own.
pub const TRANSFER_PORT: u32 = 9901;
/// Its port for [`crate::events`] (ADR 0035): a call there waits for the next change. An agent that has it says so in its
/// greeting (`events_port`).
pub const EVENTS_PORT: u32 = 9902;
/// The default time an agent call may take.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(15);
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
const GREETING_TIMEOUT: Duration = Duration::from_secs(10);
const RETRY_EVERY: Duration = Duration::from_secs(2);

/// What the services need of the agent: calls, and waiting for a session. Fakes stand in for it in tests.
pub trait Agent: Send + Sync {
    /// Calls `method` with `params` (`null` sends `{}`); `timeout` bounds the wait for each answer line.
    fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, AgentError>;

    /// Waits up to `timeout` for a session; `true` when there is one.
    fn wait_connected(&self, _timeout: Duration) -> bool {
        true
    }
}

/// Called with `(true, hello)` when a session opens and `(false, {})` when it ends. It runs while the client
/// holds its session lock: it must not call the client on its own thread.
pub type OnChange = Box<dyn Fn(bool, &Value) + Send + Sync>;

struct Session {
    writer: Box<dyn Write + Send>,
    closer: Closer,
    lines: Lines,
}

impl Drop for Session {
    fn drop(&mut self) {
        (self.closer)();
    }
}

pub struct AgentClient {
    connector: Box<dyn Connector>,
    key: AgentKey,
    on_change: OnChange,
    session: Mutex<Option<Session>>,
    ids: AtomicU64,
    connected: Signal,
    hello: Mutex<Value>,
    retry_every: Duration,
    /// The image has no agent: nothing is tried.
    absent: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Python's truth of a JSON value.
pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(members) => !members.is_empty(),
    }
}

/// A line as a JSON object; an empty line is `{}`.
fn object(line: &str) -> Option<Map<String, Value>> {
    if line.is_empty() {
        return Some(Map::new());
    }
    match serde_json::from_str(line) {
        Ok(Value::Object(members)) => Some(members),
        _ => None,
    }
}

impl AgentClient {
    pub fn new(connector: Box<dyn Connector>, key: AgentKey, on_change: OnChange) -> AgentClient {
        AgentClient {
            connector,
            key,
            on_change,
            session: Mutex::new(None),
            ids: AtomicU64::new(1),
            connected: Signal::new(),
            hello: Mutex::new(Value::Object(Map::new())),
            retry_every: RETRY_EVERY,
            absent: false,
        }
    }

    /// For an image without the agent: every call answers `not_supported` at once instead of waiting for a session.
    pub fn absent(mut self, absent: bool) -> AgentClient {
        self.absent = absent;
        self
    }

    /// Whether the image has no agent (ADR 0047).
    pub fn is_absent(&self) -> bool {
        self.absent
    }

    /// The pause between attempts of [`AgentClient::connect`] (2 s; shorter in tests).
    pub fn with_retry_every(mut self, pause: Duration) -> AgentClient {
        self.retry_every = pause;
        self
    }

    pub fn is_connected(&self) -> bool {
        self.connected.is_set()
    }

    /// The agent's greeting of the current session (`version`, `nonce`, …); `{}` before the first.
    pub fn hello(&self) -> Value {
        lock(&self.hello).clone()
    }

    /// Tries until the agent answers or `timeout` passes (the guest may still be booting).
    pub fn connect(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while !self.absent && Instant::now() < deadline {
            {
                let mut session = lock(&self.session);
                if session.is_some() || self.open(&mut session) {
                    return true;
                }
            }
            thread::sleep(self.retry_every);
        }
        false
    }

    /// Opens a session into `slot`: the greeting, the HMAC answer, the agent's `ok`.
    fn open(&self, slot: &mut Option<Session>) -> bool {
        let Ok(link) = self.connector.open(OPEN_TIMEOUT) else {
            return false;
        };
        let (reader, writer, closer) = link.into_parts();
        let mut session = Session {
            writer,
            closer,
            lines: Lines::spawn(reader),
        };
        let Some(hello) = self.greet(&mut session) else {
            return false;
        };
        *slot = Some(session);
        let hello = Value::Object(hello);
        *lock(&self.hello) = hello.clone();
        self.connected.set();
        (self.on_change)(true, &hello);
        true
    }

    fn greet(&self, session: &mut Session) -> Option<Map<String, Value>> {
        let hello = object(&session.lines.read(GREETING_TIMEOUT).ok()?)?;
        let nonce = match hello.get("nonce") {
            None => Vec::new(),
            Some(Value::String(text)) => from_hex(text)?,
            Some(_) => return None,
        };
        let tag = to_hex(&hmac_sha256(self.key.bytes(), &nonce));
        let auth = format!("{}\n", json!({ "auth": tag }));
        session.writer.write_all(auth.as_bytes()).ok()?;
        let answer = match session.lines.read(GREETING_TIMEOUT) {
            Ok(line) => object(&line)?,
            Err(LineError::Closed) => Map::new(),
            Err(LineError::Timeout) => return None,
        };
        truthy(answer.get("ok").unwrap_or(&Value::Null)).then_some(hello)
    }

    fn drop_session(&self, slot: &mut Option<Session>) {
        *slot = None;
        if self.connected.is_set() {
            self.connected.clear();
            (self.on_change)(false, &Value::Object(Map::new()));
        }
    }

    fn exchange(
        session: &mut Session,
        message: &Value,
        id: u64,
        timeout: Duration,
    ) -> Option<Value> {
        let line = format!("{message}\n");
        session.writer.write_all(line.as_bytes()).ok()?;
        loop {
            let line = session.lines.read(timeout).ok()?;
            // Only the greeting reads an empty line as `{}`; in place of an answer it ends the session.
            if line.is_empty() {
                return None;
            }
            let response = Value::Object(object(&line)?);
            if response.get("id").and_then(Value::as_f64) == Some(id as f64) {
                return Some(response);
            }
        }
    }

    fn call_session(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, AgentError> {
        if self.absent {
            return Err(AgentError::absent());
        }
        let mut slot = lock(&self.session);
        if slot.is_none() && !self.open(&mut slot) {
            return Err(AgentError::unavailable("luzarix-agent is not connected"));
        }
        let id = self.ids.fetch_add(1, Ordering::Relaxed);
        let params = if params.is_null() { json!({}) } else { params };
        let message = json!({ "id": id, "method": method, "params": params });
        let response = slot
            .as_mut()
            .and_then(|session| Self::exchange(session, &message, id, timeout));
        match response {
            Some(response) => Ok(response),
            None => {
                self.drop_session(&mut slot);
                Err(AgentError::unavailable(format!(
                    "{method}: the agent session ended"
                )))
            }
        }
    }
}

/// The result of a response, or its error.
fn outcome(response: Value) -> Result<Value, AgentError> {
    if let Some(error) = response.get("error") {
        let kind = error
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("internal_error");
        let message = error.get("message").and_then(Value::as_str).unwrap_or("");
        return Err(AgentError::new(AgentErrorKind::from_wire(kind), message));
    }
    Ok(response.get("result").cloned().unwrap_or(Value::Null))
}

impl Agent for AgentClient {
    fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, AgentError> {
        outcome(self.call_session(method, params, timeout)?)
    }

    fn wait_connected(&self, timeout: Duration) -> bool {
        self.connected.wait(timeout)
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
