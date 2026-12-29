// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Recorded LVMP sessions (`tests/lvmp/sessions/*.jsonl`, format: `docs/lvmp.md`, "Recorded sessions").
//!
//! Every message decodes into the typed protocol and survives a round trip; requests decode through the
//! server path; each response answers an earlier request; the transcript matches its insta snapshot.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use luz_control::protocol::{Id, Message, decode_request};
use serde_json::Value;

fn sessions_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../tests/lvmp/sessions")
}

fn session_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(sessions_dir())
        .expect("tests/lvmp/sessions exists")
        .map(|entry| entry.expect("readable entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .collect();
    files.sort();
    files
}

/// Lines after the header, as (from, message).
fn entries(path: &Path) -> Vec<(String, Value)> {
    let text = std::fs::read_to_string(path).expect("readable session");
    let mut lines = text.lines();
    let header: Value = serde_json::from_str(lines.next().expect("header")).expect("header JSON");
    assert_eq!(
        header["lvmp_session"],
        1,
        "{}: session format",
        path.display()
    );
    lines
        .map(|line| {
            let entry: Value = serde_json::from_str(line).expect("entry JSON");
            (
                entry["from"].as_str().expect("from").to_string(),
                entry["message"].clone(),
            )
        })
        .collect()
}

fn assert_round_trip(message: &Message) {
    let again: Message = serde_json::from_value(serde_json::to_value(message).expect("encode"))
        .expect("decode again");
    assert_eq!(*message, again, "round trip");
}

/// Client lines go through the server decoding path; a rejected request is part of the contract too.
fn describe_client(raw: &Value, pending: &mut HashMap<Id, String>) -> String {
    let id: Id = serde_json::from_value(raw["id"].clone()).expect("client request id");
    let method = raw["method"]
        .as_str()
        .expect("client request method")
        .to_string();
    pending.insert(id.clone(), method.clone());
    match decode_request(&serde_json::to_vec(raw).expect("encode line")) {
        Ok(request) => {
            assert_round_trip(&Message::Request(request));
            format!("client request {id:?} {method}")
        }
        Err(response) => {
            let outcome = serde_json::to_value(&response.outcome).expect("outcome");
            format!(
                "client request {id:?} {method} rejected {}",
                outcome["error"]["data"]["kind"]
            )
        }
    }
}

fn describe_server(raw: &Value, pending: &mut HashMap<Id, String>) -> String {
    let message: Message = serde_json::from_value(raw.clone()).expect("typed server message");
    assert_round_trip(&message);
    match message {
        Message::Response(response) => {
            let id = response.id.clone().expect("response id");
            let method = pending
                .remove(&id)
                .expect("response answers a pending request");
            let outcome = serde_json::to_value(&response.outcome).expect("outcome");
            let kind = outcome
                .get("error")
                .map_or("result".into(), |e| e["data"]["kind"].to_string());
            format!("server response {id:?} {method} {kind}")
        }
        Message::Notification(notification) => {
            format!("server event {}", notification.event.name())
        }
        Message::Request(request) => panic!("server sent a request: {request:?}"),
    }
}

fn describe(from: &str, raw: &Value, pending: &mut HashMap<Id, String>) -> String {
    match from {
        "client" => describe_client(raw, pending),
        "server" => describe_server(raw, pending),
        other => panic!("unknown direction {other}"),
    }
}

#[test]
fn recorded_sessions_decode_and_match_snapshots() {
    let files = session_files();
    assert!(!files.is_empty(), "no recorded sessions");
    for path in files {
        let mut pending = HashMap::new();
        let transcript: Vec<String> = entries(&path)
            .iter()
            .map(|(from, raw)| describe(from, raw, &mut pending))
            .collect();
        assert!(
            pending.is_empty(),
            "{}: unanswered requests {pending:?}",
            path.display()
        );
        let name = path
            .file_stem()
            .expect("file name")
            .to_string_lossy()
            .to_string();
        insta::assert_snapshot!(name, transcript.join("\n"));
    }
}
