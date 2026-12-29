// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Clock source policy; time sync after pause, snapshot restore and host sleep.
//!
//! The time keeper sets the guest clock from the host clock through the agent (`time.get` / `time.set`): at
//! connection and every `interval`; a correction only when the offset exceeds `threshold_ms`. Corrections go
//! to the caller's log. Android's time service keeps the answer of its last NTP question, does not know of a standstill,
//! and puts its old time back when its network returns: images since `luz32` are told the computer's time with every
//! `time.set`, so the first look of a runtime always sets it; a corrected clock is looked at again soon for the others.

#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use luz_agent::{Agent, AgentError, AgentErrorKind, CALL_TIMEOUT, Log, Signal};
use serde_json::{Value, json};

pub const INTERVAL: Duration = Duration::from_secs(600);
pub const THRESHOLD_MS: i64 = 50;
/// When a corrected clock is looked at again, each time after the look before; the network of a restored Android is
/// back after about 10 s.
const SOON: &[Duration] = &[
    Duration::from_secs(3),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
];
/// How long the loop waits for a session before it looks at its stop again.
const CONNECTED_CHECK: Duration = Duration::from_secs(1);

/// Unix time in seconds.
pub type WallClock = Box<dyn Fn() -> f64 + Send + Sync>;

pub struct TimeKeeper {
    agent: Arc<dyn Agent>,
    log: Log,
    interval: Duration,
    threshold_ms: i64,
    clock: WallClock,
    soon: &'static [Duration],
    next: Mutex<Next>,
}

/// The next look at the clock.
struct Next {
    /// How many of the looks after a correction are done.
    done: usize,
    due: Instant,
}

fn system_seconds() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64())
}

/// The guest's `unix_ms` of a `time.get` result.
fn unix_ms(result: &Value) -> Result<i64, AgentError> {
    let value = result.get("unix_ms").ok_or_else(|| {
        AgentError::new(
            AgentErrorKind::InternalError,
            "time.get: no unix_ms in the answer",
        )
    })?;
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|ms| ms as i64))
        .ok_or_else(|| {
            AgentError::new(
                AgentErrorKind::InternalError,
                "time.get: unix_ms is not a number",
            )
        })
}

impl TimeKeeper {
    /// A keeper with the defaults: every 10 minutes, corrections above 50 ms.
    pub fn new(agent: Arc<dyn Agent>, log: Log) -> TimeKeeper {
        TimeKeeper::with(agent, log, INTERVAL, THRESHOLD_MS, Box::new(system_seconds))
    }

    pub fn with(
        agent: Arc<dyn Agent>,
        log: Log,
        interval: Duration,
        threshold_ms: i64,
        clock: WallClock,
    ) -> TimeKeeper {
        TimeKeeper {
            agent,
            log,
            interval,
            threshold_ms,
            clock,
            soon: SOON,
            next: Mutex::new(Next {
                done: SOON.len(),
                due: Instant::now(),
            }),
        }
    }

    fn next(&self) -> MutexGuard<'_, Next> {
        self.next.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the corrected offset (guest − host, ms), or `None` when no correction was needed
    /// (LVMP `vm.time.sync` answers `corrected_ms` = −offset, or 0).
    pub fn sync(&self) -> Result<Option<i64>, AgentError> {
        self.sync_as(false)
    }

    fn sync_as(&self, first: bool) -> Result<Option<i64>, AgentError> {
        let found = self.look(first);
        let mut next = self.next();
        next.done = match found {
            Ok(Some(_)) => 0,
            Ok(None) => next.done.saturating_add(1),
            // Not known: asked again before the long wait.
            Err(_) => next.done.min(self.soon.len() - 1),
        };
        let wait = self.soon.get(next.done).copied();
        next.due = Instant::now() + wait.unwrap_or(self.interval);
        found
    }

    fn look(&self, first: bool) -> Result<Option<i64>, AgentError> {
        let before = (self.clock)();
        let guest = unix_ms(&self.agent.call("time.get", json!({}), CALL_TIMEOUT)?)?;
        let host = ((before + (self.clock)()) / 2.0 * 1000.0) as i64;
        let offset = guest - host;
        let right = offset.abs() <= self.threshold_ms;
        if right && !first {
            return Ok(None);
        }
        let now_ms = ((self.clock)() * 1000.0) as i64;
        self.agent
            .call("time.set", json!({ "unix_ms": now_ms }), CALL_TIMEOUT)?;
        if right {
            return Ok(None);
        }
        (self.log)(&format!("guest clock corrected by {} ms", -offset));
        Ok(Some(offset))
    }

    /// Syncs at every session, every `interval` and soon after every correction, whoever asked for it, until `stop`.
    pub fn run(&self, stop: &Signal) {
        let mut first = true;
        while !stop.is_set() {
            if !self.agent.wait_connected(CONNECTED_CHECK) {
                continue;
            }
            match self.sync_as(first) {
                Ok(_) => first = false,
                Err(error) => (self.log)(&format!("time sync: {error}")),
            }
            self.wait_until_due(stop);
        }
    }

    fn wait_until_due(&self, stop: &Signal) {
        loop {
            let left = self.next().due.saturating_duration_since(Instant::now());
            // Another caller's correction brings the next look forward.
            if left.is_zero() || stop.wait(left.min(CONNECTED_CHECK)) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
