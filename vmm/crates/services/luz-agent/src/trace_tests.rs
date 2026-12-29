// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Recordings against a stand-in of the agent.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::base64::encode;
use crate::testing::{FakeAgent, refused};

const SECOND: Duration = Duration::from_secs(1);

/// An agent whose recording is complete at the second question and holds `bytes`, read in parts of 4.
fn agent(bytes: &'static [u8]) -> Arc<FakeAgent> {
    let asked = AtomicU64::new(0);
    FakeAgent::new(move |method, params| {
        if method != "trace.begin" {
            assert_eq!(params["session"], 7);
        }
        Ok(match method {
            "trace.begin" => json!({"session": 7, "boot_ns": 5_000_000_000_u64}),
            "trace.state" => {
                let done = asked.fetch_add(1, Ordering::Relaxed) > 0;
                json!({"done": done, "boot_ns": 9_000_000_000_u64})
            }
            "trace.read" => {
                let from = params["offset"].as_u64().unwrap_or(0) as usize;
                let to = bytes.len().min(from + 4);
                json!({"data": encode(&bytes[from..to]), "eof": to == bytes.len()})
            }
            _ => json!({}),
        })
    })
}

#[test]
fn a_recording_comes_whole() {
    let agent = agent(b"0123456789");
    let recording = Recording::begin(agent.as_ref(), 2 * SECOND, &json!(["input"])).unwrap();
    recording.wait(&Signal::new()).unwrap();
    let mut out = Vec::new();
    assert_eq!(recording.save(&mut out).unwrap(), 10);
    assert_eq!(out, b"0123456789");
    drop(recording);
    let calls = ["begin", "state", "state", "read", "read", "read", "end"];
    assert_eq!(agent.methods(), calls.map(|call| format!("trace.{call}")));
    let begun = agent.calls.lock().unwrap()[0].1.clone();
    assert_eq!(begun, json!({"duration_ms": 2000, "categories": ["input"]}));
}

#[test]
fn the_guests_clock_goes_on_between_the_answers() {
    let agent = agent(b"");
    let recording = Recording::begin(agent.as_ref(), SECOND, &json!([])).unwrap();
    let later = Instant::now() + 10 * SECOND;
    let told = recording.boot_ns(later);
    assert!((15_000_000_000..15_500_000_000).contains(&told), "{told}");
    assert_eq!(recording.boot_ns(later + SECOND) - told, 1_000_000_000);
    recording.wait(&Signal::new()).unwrap();
    let corrected = recording.boot_ns(Instant::now());
    assert!(
        (9_000_000_000..9_500_000_000).contains(&corrected),
        "{corrected}"
    );
    // All categories: the member is left out.
    let begun = agent.calls.lock().unwrap()[0].1.clone();
    assert_eq!(begun, json!({"duration_ms": 1000}));
}

#[test]
fn a_device_that_stops_ends_it() {
    let agent = agent(b"");
    let stopping = Signal::new();
    stopping.set();
    let recording = Recording::begin(agent.as_ref(), SECOND, &json!([])).unwrap();
    let ended = recording.wait(&stopping);
    assert!(matches!(ended, Err(TraceError::Stopped)));
    drop(recording);
    assert_eq!(agent.methods(), ["trace.begin", "trace.end"]);
}

#[test]
fn what_the_agent_refuses_is_told() {
    let old = FakeAgent::new(|_, _| Err(refused("not_supported")));
    let refusal = Recording::begin(old.as_ref(), SECOND, &json!([])).err();
    assert_eq!(refusal, Some(refused("not_supported")));
    assert_eq!(old.methods(), ["trace.begin"], "there is nothing to end");
    let endless = FakeAgent::new(|_, _| Ok(json!({"session": 7, "data": "", "eof": false})));
    let recording = Recording::begin(endless.as_ref(), SECOND, &json!([])).unwrap();
    let ended = recording.save(&mut Vec::new());
    assert!(matches!(ended, Err(TraceError::Agent(_))));
}
