// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The cases of `tests/runtime/test_health.py`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::error::AgentError;

#[derive(Default)]
pub(super) struct Guest {
    started_ms: i64,
    entries: Vec<Value>,
    memory: Value,
    pub(super) unsupported: bool,
}

pub(super) struct FakeAgent(pub(super) Mutex<Guest>);

impl FakeAgent {
    pub(super) fn new() -> Arc<FakeAgent> {
        Arc::new(FakeAgent(Mutex::new(Guest {
            started_ms: 1000,
            memory: json!({"total_kb": 2_014_316, "available_kb": 1_552_396}),
            ..Guest::default()
        })))
    }

    fn add(&self, kind: &str, process: &str, reason: &str, at_ms: Option<i64>) {
        let mut guest = self.0.lock().unwrap();
        let seq = guest.entries.len() + 1;
        let at_ms = at_ms.unwrap_or(2000 + guest.entries.len() as i64);
        guest.entries.push(
            json!({"seq": seq, "kind": kind, "process": process, "reason": reason, "at_ms": at_ms}),
        );
    }

    fn memory(&self, available_mib: i64) {
        self.0.lock().unwrap().memory =
            json!({"total_kb": 2_014_316, "available_kb": available_mib * 1024});
    }
}

impl Agent for FakeAgent {
    fn call(&self, method: &str, params: Value, _timeout: Duration) -> Result<Value, AgentError> {
        assert_eq!(method, "health.read");
        let guest = self.0.lock().unwrap();
        if guest.unsupported {
            return Err(AgentError::new(
                AgentErrorKind::NotSupported,
                "no method health.read",
            ));
        }
        let after = params["after"].as_i64().unwrap();
        let entries: Vec<&Value> = guest
            .entries
            .iter()
            .filter(|e| e["seq"].as_i64().unwrap() > after)
            .collect();
        Ok(
            json!({"started_ms": guest.started_ms, "seq": guest.entries.len(), "entries": entries,
                  "memory": guest.memory}),
        )
    }
}

pub(super) fn scratch(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("luz-agent-health-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

pub(super) fn watcher(
    folder: &Path,
    agent: &Arc<FakeAgent>,
) -> (HealthWatcher, Arc<Mutex<Vec<Value>>>) {
    let notes = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&notes);
    let agent: Arc<dyn Agent> = agent.clone();
    let watcher = HealthWatcher::new(
        agent,
        folder.join("tombstones"),
        Arc::new(move |issue| seen.lock().unwrap().push(issue)),
        Arc::new(|_| {}),
    );
    (watcher, notes)
}

fn pairs(notes: &[Value], member: &str) -> Vec<(String, i64)> {
    let mut pairs: Vec<(String, i64)> = notes
        .iter()
        .map(|n| {
            (
                n[member].as_str().unwrap().to_string(),
                n["count"].as_i64().unwrap(),
            )
        })
        .collect();
    pairs.sort();
    pairs
}

#[test]
fn anrs_of_one_package_are_counted_and_announced_once_per_poll() {
    let folder = scratch("anr");
    let agent = FakeAgent::new();
    let (watcher, notes) = watcher(&folder, &agent);
    for _ in 0..3 {
        agent.add(
            "anr",
            "com.android.phone",
            "failed to complete startup",
            None,
        );
    }
    watcher.poll();
    {
        let notes = notes.lock().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(
            (notes[0]["count"].as_i64(), notes[0]["kind"].as_str()),
            (Some(3), Some("anr"))
        );
        assert_eq!(notes[0]["reason"], "failed to complete startup");
    }
    agent.add(
        "anr",
        "com.android.phone",
        "failed to complete startup",
        None,
    );
    agent.add(
        "crash",
        "com.example",
        "java.lang.IllegalStateException: x",
        None,
    );
    watcher.poll();
    assert_eq!(
        pairs(&notes.lock().unwrap()[1..], "kind"),
        [("anr".to_string(), 4), ("crash".to_string(), 1)]
    );
    watcher.poll();
    assert_eq!(notes.lock().unwrap().len(), 3);
    let report = watcher.report();
    let kinds: Vec<&str> = report["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["crash", "anr"]);
    assert_eq!(
        report["memory"],
        json!({"total_mib": 1967, "available_mib": 1516})
    );
}

#[test]
fn a_service_exiting_again_and_again_is_a_restart_loop() {
    let folder = scratch("loop");
    let agent = FakeAgent::new();
    let (watcher, notes) = watcher(&folder, &agent);
    agent.add(
        "service_exit",
        "vendor.x",
        "exited with status 1",
        Some(10_000),
    );
    agent.add(
        "service_exit",
        "vendor.x",
        "exited with status 1",
        Some(20_000),
    );
    watcher.poll();
    assert!(notes.lock().unwrap().is_empty());
    agent.add(
        "service_exit",
        "vendor.x",
        "exited with status 1",
        Some(30_000),
    );
    agent.add(
        "service_exit",
        "vendor.y",
        "received signal 9",
        Some(31_000),
    );
    watcher.poll();
    {
        let notes = notes.lock().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0]["kind"], "service_restarts");
        assert_eq!(pairs(&notes, "process"), [("vendor.x".to_string(), 3)]);
    }
    agent.add(
        "service_exit",
        "vendor.x",
        "exited with status 1",
        Some(40_000),
    );
    agent.add(
        "service_exit",
        "vendor.y",
        "received signal 9",
        Some(31_000 + 6 * 60 * 1000),
    );
    watcher.poll();
    assert_eq!(
        pairs(&notes.lock().unwrap()[1..], "process"),
        [("vendor.x".to_string(), 4)]
    );
}

#[test]
fn low_memory_is_reported_once_until_memory_comes_back() {
    let folder = scratch("memory");
    let agent = FakeAgent::new();
    let (watcher, notes) = watcher(&folder, &agent);
    agent.memory(200);
    for _ in 0..8 {
        watcher.poll();
    }
    assert_eq!(
        pairs(&notes.lock().unwrap(), "kind"),
        [("low_memory".to_string(), 1)]
    );
    agent.memory(350);
    watcher.poll();
    agent.memory(200);
    for _ in 0..8 {
        watcher.poll();
    }
    assert_eq!(notes.lock().unwrap().len(), 1);
    agent.memory(500);
    watcher.poll();
    agent.memory(200);
    for _ in 0..6 {
        watcher.poll();
    }
    let counts: Vec<i64> = notes
        .lock()
        .unwrap()
        .iter()
        .map(|n| n["count"].as_i64().unwrap())
        .collect();
    assert_eq!(counts, [1, 2]);
}

#[test]
fn an_agent_started_again_does_not_count_old_entries_twice() {
    let folder = scratch("restart");
    let agent = FakeAgent::new();
    let (watcher, notes) = watcher(&folder, &agent);
    agent.add("anr", "com.a", "", Some(1500));
    watcher.poll();
    {
        let mut guest = agent.0.lock().unwrap();
        guest.started_ms = 5000;
        guest.entries.clear();
    }
    agent.add("anr", "com.a", "", Some(1500)); // read again from Android's log by the new agent
    agent.add("anr", "com.a", "", Some(6000));
    watcher.poll();
    let counts: Vec<i64> = notes
        .lock()
        .unwrap()
        .iter()
        .map(|n| n["count"].as_i64().unwrap())
        .collect();
    assert_eq!(counts, [1, 2]);
}
