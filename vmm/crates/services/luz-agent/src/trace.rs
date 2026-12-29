// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A recording of Android's own `perfetto` (ADR 0045), made in the guest and brought to the host. Every call is short, so
//! that all of it goes over the session the services share: the port of the transfers has room for one session, and an
//! installation would wait for the recording.

use std::io::{self, Write};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::base64::decode;
use crate::client::{Agent, CALL_TIMEOUT};
use crate::error::{AgentError, AgentErrorKind};
use crate::signal::Signal;

const POLL: Duration = Duration::from_millis(500);
/// What perfetto may need after its time to write the file.
const GRACE: Duration = Duration::from_secs(30);
/// More than the guest's buffers hold.
const SIZE_LIMIT: u64 = 128 << 20;

#[derive(Debug)]
pub enum TraceError {
    /// The device stops.
    Stopped,
    /// The file on the host could not be written.
    Write(io::Error),
    Agent(AgentError),
}

impl From<AgentError> for TraceError {
    fn from(error: AgentError) -> TraceError {
        TraceError::Agent(error)
    }
}

fn wrong(message: &str) -> AgentError {
    AgentError::new(AgentErrorKind::InternalError, message)
}

/// The boot time of the guest, the clock of its recording, between the answers that tell it.
struct GuestClock(Mutex<(Instant, u64)>);

/// A recording that runs or waits to be read; the guest forgets it when this goes.
pub struct Recording<'a> {
    agent: &'a dyn Agent,
    session: Value,
    clock: GuestClock,
    ends_by: Instant,
}

impl<'a> Recording<'a> {
    /// Starts one of `duration` with the categories of ADR 0045 (none: all of them).
    pub fn begin(
        agent: &'a dyn Agent,
        duration: Duration,
        categories: &Value,
    ) -> Result<Recording<'a>, AgentError> {
        let mut params = json!({"duration_ms": duration.as_millis() as u64});
        if categories.as_array().is_some_and(|named| !named.is_empty()) {
            params["categories"] = categories.clone();
        }
        let asked = Instant::now();
        let answer = agent.call("trace.begin", params, CALL_TIMEOUT)?;
        let recording = Recording {
            agent,
            session: answer["session"].clone(),
            clock: GuestClock(Mutex::new((asked, 0))),
            ends_by: Instant::now() + duration + GRACE,
        };
        recording.clock.told(asked, &answer);
        Ok(recording)
    }

    /// The guest's boot time at `moment`, in nanoseconds.
    pub fn boot_ns(&self, moment: Instant) -> u64 {
        self.clock.at(moment)
    }

    /// Waits until the recording is complete; `stopping` ends it early.
    pub fn wait(&self, stopping: &Signal) -> Result<(), TraceError> {
        loop {
            if stopping.wait(POLL) {
                return Err(TraceError::Stopped);
            }
            let asked = Instant::now();
            let state = self.call("trace.state", json!({}))?;
            self.clock.told(asked, &state);
            if state["done"] == true {
                return Ok(());
            }
            if Instant::now() > self.ends_by {
                return Err(wrong("the trace in the device does not end").into());
            }
        }
    }

    /// Writes a complete recording into `out`; its size.
    pub fn save(&self, out: &mut dyn Write) -> Result<u64, TraceError> {
        let mut offset = 0;
        loop {
            let part = self.call("trace.read", json!({"offset": offset}))?;
            let data = part["data"].as_str().and_then(decode);
            let data = data.ok_or_else(|| wrong("a part of the trace was not understood"))?;
            out.write_all(&data).map_err(TraceError::Write)?;
            offset += data.len() as u64;
            if part["eof"] == true {
                return Ok(offset);
            }
            if data.is_empty() || offset > SIZE_LIMIT {
                return Err(wrong("the trace of the device has no end").into());
            }
        }
    }

    fn call(&self, method: &str, mut params: Value) -> Result<Value, AgentError> {
        params["session"] = self.session.clone();
        self.agent.call(method, params, CALL_TIMEOUT)
    }
}

impl Drop for Recording<'_> {
    fn drop(&mut self) {
        // A guest that cannot be told ends it by itself after half a minute.
        let _ = self.call("trace.end", json!({}));
    }
}

impl GuestClock {
    /// Takes `boot_ns` of an answer to a question asked at `asked`: it was true half-way between them.
    fn told(&self, asked: Instant, answer: &Value) {
        if let Some(boot_ns) = answer["boot_ns"].as_u64() {
            let moment = asked + asked.elapsed() / 2;
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = (moment, boot_ns);
        }
    }

    fn at(&self, moment: Instant) -> u64 {
        let (known, boot_ns) = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let nanos = |passed: Duration| u64::try_from(passed.as_nanos()).unwrap_or(u64::MAX);
        match moment.checked_duration_since(known) {
            Some(passed) => boot_ns.saturating_add(nanos(passed)),
            None => boot_ns.saturating_sub(nanos(known - moment)),
        }
    }
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
