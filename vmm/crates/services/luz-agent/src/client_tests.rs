// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the agent session over an in-memory duplex.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::testing::{Absent, Guest, GuestConnector, Reply};

const KEY: [u8; 32] = [0x5a; 32];

type Changes = Arc<Mutex<Vec<(bool, Value)>>>;

fn client(guest: &Arc<Guest>, key: [u8; 32]) -> (AgentClient, Changes) {
    let changes = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&changes);
    let client = AgentClient::new(
        Box::new(GuestConnector(Arc::clone(guest))),
        AgentKey::from_bytes(key),
        Box::new(move |connected, hello| seen.lock().unwrap().push((connected, hello.clone()))),
    )
    .with_retry_every(Duration::from_millis(10));
    (client, changes)
}

fn echo() -> Arc<Guest> {
    Guest::new(KEY, |method, params| match method {
        "echo" => Reply::Result(params.clone()),
        "fail" => Reply::Error("vm_state", "no text field has the focus"),
        "stray" => Reply::Stray(json!(7)),
        "quiet" => Reply::Silence,
        "bye" => Reply::Hangup,
        "blank" => Reply::Blank,
        _ => Reply::Error("not_supported", "no such method"),
    })
}

const SHORT: Duration = Duration::from_millis(300);

#[test]
fn a_session_authenticates_and_answers_calls() {
    let guest = echo();
    let (agent, changes) = client(&guest, KEY);
    assert!(agent.connect(Duration::from_secs(5)));
    assert!(agent.is_connected() && agent.wait_connected(Duration::ZERO));
    assert_eq!(agent.hello()["version"], "1.4.0");
    assert_eq!(
        agent.call("echo", json!({"a": 1}), CALL_TIMEOUT).unwrap(),
        json!({"a": 1})
    );
    assert_eq!(
        agent.call("echo", Value::Null, CALL_TIMEOUT).unwrap(),
        json!({})
    );
    assert_eq!(
        agent.call("stray", Value::Null, CALL_TIMEOUT).unwrap(),
        json!(7)
    );
    assert_eq!(guest.opens.load(Ordering::SeqCst), 1);
    let changes = changes.lock().unwrap();
    assert_eq!(changes.len(), 1);
    assert!(changes[0].0 && changes[0].1["protocol"] == "luzarix-agent/1");
}

#[test]
fn agent_errors_keep_their_kind_and_message() {
    let guest = echo();
    let (agent, _) = client(&guest, KEY);
    let error = agent.call("fail", Value::Null, CALL_TIMEOUT).unwrap_err();
    assert_eq!(
        (error.kind, error.message.as_str()),
        (AgentErrorKind::VmState, "no text field has the focus")
    );
    let error = agent.call("other", Value::Null, CALL_TIMEOUT).unwrap_err();
    assert_eq!(error.kind, AgentErrorKind::NotSupported);
    assert_eq!(
        outcome(json!({"id": 1, "error": {}})).unwrap_err().kind,
        AgentErrorKind::InternalError
    );
    assert_eq!(outcome(json!({"id": 1})).unwrap(), Value::Null);
}

#[test]
fn a_wrong_key_never_connects() {
    let guest = echo();
    let (agent, changes) = client(&guest, [1; 32]);
    assert!(!agent.connect(Duration::from_millis(50)));
    let error = agent.call("echo", Value::Null, CALL_TIMEOUT).unwrap_err();
    assert_eq!(
        (error.kind, error.message.as_str()),
        (
            AgentErrorKind::GuestUnavailable,
            "luzarix-agent is not connected"
        )
    );
    assert!(changes.lock().unwrap().is_empty() && !agent.is_connected());
}

#[test]
fn an_ended_session_is_reported_and_opened_again() {
    let guest = echo();
    let (agent, changes) = client(&guest, KEY);
    let error = agent.call("bye", Value::Null, CALL_TIMEOUT).unwrap_err();
    assert_eq!(error.kind, AgentErrorKind::GuestUnavailable);
    assert_eq!(error.message, "bye: the agent session ended");
    assert!(!agent.is_connected());
    assert_eq!(
        agent.call("echo", json!({"b": 2}), CALL_TIMEOUT).unwrap(),
        json!({"b": 2})
    );
    assert_eq!(guest.opens.load(Ordering::SeqCst), 2);
    let flags: Vec<bool> = changes
        .lock()
        .unwrap()
        .iter()
        .map(|(connected, _)| *connected)
        .collect();
    assert_eq!(flags, [true, false, true]);
}

#[test]
fn a_silent_agent_times_out_and_the_session_ends() {
    let guest = echo();
    let (agent, _) = client(&guest, KEY);
    let error = agent.call("quiet", Value::Null, SHORT).unwrap_err();
    assert_eq!(error.message, "quiet: the agent session ended");
    assert!(!agent.is_connected());
    assert!(agent.call("echo", Value::Null, CALL_TIMEOUT).is_ok());
}

#[test]
fn an_empty_line_instead_of_an_answer_ends_the_session() {
    let guest = echo();
    let (agent, _) = client(&guest, KEY);
    let error = agent.call("blank", Value::Null, CALL_TIMEOUT).unwrap_err();
    assert_eq!(error.message, "blank: the agent session ended");
    assert!(!agent.is_connected());
}

#[test]
fn no_guest_means_no_session() {
    let agent = AgentClient::new(
        Box::new(Absent),
        AgentKey::from_bytes(KEY),
        Box::new(|_, _| {}),
    )
    .with_retry_every(Duration::from_millis(10));
    assert!(!agent.connect(Duration::from_millis(30)));
    assert!(!agent.connect(Duration::ZERO));
    assert!(!agent.wait_connected(Duration::from_millis(10)));
    assert_eq!(
        agent.call("echo", Value::Null, SHORT).unwrap_err().kind,
        AgentErrorKind::GuestUnavailable
    );
}

#[test]
fn python_truth() {
    for (value, truth) in [
        (json!(null), false),
        (json!(false), false),
        (json!(0), false),
        (json!(""), false),
        (json!(true), true),
        (json!(1), true),
        (json!("ok"), true),
    ] {
        assert_eq!(truthy(&value), truth, "{value}");
    }
}

#[test]
fn without_an_agent_in_the_image_nothing_is_tried() {
    let guest = echo();
    let (agent, changes) = client(&guest, KEY);
    let agent = agent.absent(true);
    let start = Instant::now();
    assert!(!agent.connect(Duration::from_secs(30)));
    let error = agent
        .call("echo", Value::Null, Duration::from_secs(30))
        .unwrap_err();
    assert!(error.is_absent());
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(guest.opens.load(Ordering::SeqCst), 0);
    assert!(changes.lock().unwrap().is_empty());
}
