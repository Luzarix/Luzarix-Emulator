// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Health of one running device (LVMP 1.6 `vm.health` and the event `vm.health_issue`, ADR 0014).
//!
//! Every few seconds the watcher reads the agent's `health.read` (ANRs, crashes, framework restarts, init
//! services ending with an error, the guest's memory) and the tombstones the guest sends (native crashes; each
//! comes as a text file and a protobuf file, the text one counts). It counts each kind of trouble per process
//! and announces every changed count once per poll:
//! - an init service ending with an error is trouble as a loop only: from the third exit within 5 minutes
//!   (`service_restarts`, counting those exits);
//! - available memory below 300 MB in 6 samples in a row (30 s) is `low_memory`, once until it is back above
//!   400 MB.
//!
//! An agent that started again reads Android's logs from their start: entries older than its start were
//! counted already and are skipped.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

pub use crate::issues::{Issue, Memory};
pub use crate::tombstone::tombstone_issue;

use crate::Log;
use crate::client::Agent;
use crate::error::AgentErrorKind;
use crate::issues::{Changed, Issues};
use crate::signal::Signal;
use crate::tombstone::{arrived, text_files};
use crate::values::{integer, now_ms, text};

pub const POLL: Duration = Duration::from_secs(5);
const LOOP_EXITS: usize = 3;
const LOOP_WINDOW_MS: i64 = 5 * 60 * 1000;
const LOW_MIB: i64 = 300;
const BACK_MIB: i64 = 400;
const LOW_SAMPLES: u32 = 6;
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// Called with every changed issue, as the JSON of `vm.health_issue`.
pub type Notify = Arc<dyn Fn(Value) + Send + Sync>;

/// Where the reading of the sources stands.
#[derive(Default)]
struct Reading {
    after: i64,
    agent_started: Option<i64>,
    skip_before: i64,
    exits: HashMap<String, VecDeque<i64>>,
    low: u32,
    low_reported: bool,
    seen: HashSet<String>,
}

pub struct HealthWatcher {
    agent: Arc<dyn Agent>,
    tombstones: PathBuf,
    notify: Notify,
    log: Log,
    issues: Mutex<Issues>,
    reading: Mutex<Reading>,
    answers: AtomicU64,
    /// Outside `reading`, which is held while the agent is asked: the watch for a frozen device must not wait.
    agent_off: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl HealthWatcher {
    /// A watcher of `agent` and the tombstone folder; tombstones already there were counted by an earlier run.
    pub fn new(
        agent: Arc<dyn Agent>,
        tombstones: PathBuf,
        notify: Notify,
        log: Log,
    ) -> HealthWatcher {
        let seen = text_files(&tombstones)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        HealthWatcher {
            agent,
            tombstones,
            notify,
            log,
            answers: AtomicU64::new(0),
            agent_off: AtomicBool::new(false),
            issues: Mutex::new(Issues::default()),
            reading: Mutex::new(Reading {
                seen,
                ..Reading::default()
            }),
        }
    }

    /// LVMP `vm.health`: the issues, latest first, and the guest's memory when known.
    pub fn report(&self) -> Value {
        lock(&self.issues).report()
    }

    /// Polls every 5 s until `stop`.
    pub fn run(&self, stop: &Signal) {
        while !stop.is_set() {
            self.poll();
            stop.wait(POLL);
        }
    }

    /// One poll of both sources; announces each changed issue once.
    pub fn poll(&self) {
        let mut changed = Changed::new();
        let mut reading = lock(&self.reading);
        if !self.agent_off.load(Ordering::SeqCst) {
            self.read_agent(&mut reading, &mut changed);
        }
        for (at_ms, text) in arrived(&self.tombstones, &mut reading.seen, now_ms()) {
            let (process, reason) = tombstone_issue(&text);
            self.count("native_crash", &process, &reason, at_ms, 1, &mut changed);
        }
        drop(reading);
        self.announce(changed);
    }

    fn count(
        &self,
        kind: &str,
        process: &str,
        reason: &str,
        at_ms: i64,
        times: i64,
        changed: &mut Changed,
    ) {
        lock(&self.issues).count(kind, process, reason, at_ms, times, changed);
    }

    fn read_agent(&self, reading: &mut Reading, changed: &mut Changed) {
        let result = match self.agent.call(
            "health.read",
            json!({ "after": reading.after }),
            READ_TIMEOUT,
        ) {
            Ok(result) => result,
            Err(error) => {
                // Any reply of the agent, an error too, shows that it is there.
                if error.kind != AgentErrorKind::GuestUnavailable {
                    self.answers.fetch_add(1, Ordering::SeqCst);
                }
                if error.kind == AgentErrorKind::NotSupported {
                    // An image whose agent has no health journal.
                    self.agent_off.store(true, Ordering::SeqCst);
                    (self.log)("health: the image's agent has no health.read; tombstones only");
                }
                return;
            }
        };
        self.answers.fetch_add(1, Ordering::SeqCst);
        let started = integer(result.get("started_ms"));
        if Some(started) != reading.agent_started {
            if reading.agent_started.is_some() {
                // The agent started again: its numbering starts from 1.
                reading.after = 0;
                reading.skip_before = started;
            }
            reading.agent_started = Some(started);
        }
        let entries = result
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for entry in entries {
            reading.after = reading.after.max(integer(entry.get("seq")));
            let at_ms = match integer(entry.get("at_ms")) {
                0 => now_ms(),
                at_ms => at_ms,
            };
            if at_ms < reading.skip_before {
                continue;
            }
            let (kind, process) = (text(entry.get("kind")), text(entry.get("process")));
            self.entry(
                reading,
                &kind,
                &process,
                &text(entry.get("reason")),
                at_ms,
                changed,
            );
        }
        self.sample_memory(reading, result.get("memory"), changed);
    }

    fn entry(
        &self,
        reading: &mut Reading,
        kind: &str,
        process: &str,
        reason: &str,
        at_ms: i64,
        changed: &mut Changed,
    ) {
        match kind {
            "anr" | "crash" | "system_restart" => {
                self.count(kind, process, reason, at_ms, 1, changed)
            }
            "service_exit" => {
                let window = reading.exits.entry(process.to_string()).or_default();
                window.push_back(at_ms);
                while window
                    .front()
                    .is_some_and(|first| at_ms - first > LOOP_WINDOW_MS)
                {
                    window.pop_front();
                }
                if window.len() >= LOOP_EXITS {
                    let times = if window.len() == LOOP_EXITS {
                        LOOP_EXITS as i64
                    } else {
                        1
                    };
                    self.count("service_restarts", process, reason, at_ms, times, changed);
                }
            }
            _ => {}
        }
    }

    fn sample_memory(&self, reading: &mut Reading, memory: Option<&Value>, changed: &mut Changed) {
        let Some(memory) = memory.and_then(Value::as_object) else {
            return;
        };
        if !memory.contains_key("available_kb") {
            return;
        }
        let sample = Memory {
            total_mib: integer(memory.get("total_kb")).div_euclid(1024),
            available_mib: integer(memory.get("available_kb")).div_euclid(1024),
        };
        lock(&self.issues).memory = Some(sample);
        if sample.available_mib < LOW_MIB {
            reading.low += 1;
            if reading.low >= LOW_SAMPLES && !reading.low_reported {
                reading.low_reported = true;
                let reason = format!(
                    "{} MB of {} MB available",
                    sample.available_mib, sample.total_mib
                );
                self.count("low_memory", "system", &reason, now_ms(), 1, changed);
            }
        } else {
            reading.low = 0;
            if sample.available_mib > BACK_MIB {
                reading.low_reported = false;
            }
        }
    }
}

#[path = "health_announce.rs"]
mod announce;

#[cfg(test)]
#[path = "health_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "health_tombstone_tests.rs"]
mod tombstone_tests;
