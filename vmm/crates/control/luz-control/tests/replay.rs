// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The recorded sessions (`tests/lvmp/sessions/*.jsonl`) replayed against the server core: handlers give the
//! recorded results, and the server must answer every client line exactly as recorded (the hello's method list
//! as a set) and deliver the recorded events to the client that asked for them.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use luz_control::protocol::types::common::Arch;
use luz_control::protocol::{ErrorObject, Event, Notification};
use luz_control::server::{MethodTable, Server, ServerInfo};
use serde_json::Value;

type Recorded = Arc<Mutex<HashMap<String, VecDeque<Value>>>>;

fn sessions() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../tests/lvmp/sessions");
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("tests/lvmp/sessions")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .collect();
    files.sort();
    files
}

fn messages(path: &PathBuf) -> Vec<(String, Value)> {
    let text = std::fs::read_to_string(path).expect("session");
    text.lines()
        .skip(1)
        .map(|line| {
            let entry: Value = serde_json::from_str(line).expect("entry");
            (
                entry["from"].as_str().expect("from").into(),
                entry["message"].clone(),
            )
        })
        .collect()
}

/// Recorded outcomes of each method, in order, taken from the responses.
fn recorded_outcomes(entries: &[(String, Value)]) -> HashMap<String, VecDeque<Value>> {
    let mut methods_by_id = HashMap::new();
    let mut outcomes: HashMap<String, VecDeque<Value>> = HashMap::new();
    for (from, message) in entries {
        if from == "client" {
            methods_by_id.insert(message["id"].to_string(), message["method"].clone());
        } else if let Some(method) = methods_by_id.get(&message["id"].to_string()) {
            let method = method.as_str().expect("method").to_string();
            outcomes
                .entry(method)
                .or_default()
                .push_back(message.clone());
        }
    }
    outcomes
}

fn server_for(hello: &Value, recorded: &Recorded) -> Server {
    let mut table = MethodTable::new();
    for name in hello["methods"].as_array().expect("methods") {
        let name: &'static str = name.as_str().expect("name").to_string().leak();
        if name == "session.hello" {
            continue;
        }
        let recorded = recorded.clone();
        table.add_value(name, move |_| {
            let mut queues = recorded.lock().expect("lock");
            let response = queues
                .get_mut(name)
                .and_then(VecDeque::pop_front)
                .expect("a recorded outcome");
            match response.get("error") {
                Some(error) => {
                    Err(serde_json::from_value::<ErrorObject>(error.clone()).expect("error"))
                }
                None => Ok(response["result"].clone()),
            }
        });
    }
    let events: Vec<&str> = hello["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|name| name.as_str().expect("event"))
        .collect();
    let info = ServerInfo::new(
        hello["server"].as_str().expect("server"),
        hello["board"].as_str().expect("board"),
        Arch::X86_64,
        &events,
    );
    Server::new(info, table)
}

fn same_hello(got: &Value, want: &Value) {
    let set = |value: &Value| {
        let mut names: Vec<String> =
            serde_json::from_value(value["result"]["methods"].clone()).expect("names");
        names.sort();
        names
    };
    assert_eq!(set(got), set(want), "hello methods");
    let (mut got, mut want) = (got.clone(), want.clone());
    got["result"]["methods"] = Value::Null;
    want["result"]["methods"] = Value::Null;
    assert_eq!(got, want, "hello");
}

#[test]
fn recorded_sessions_are_answered_as_recorded() {
    for path in sessions() {
        let entries = messages(&path);
        let hello = entries
            .iter()
            .find(|(from, _)| from == "server")
            .expect("hello answer")
            .1
            .clone();
        let outcomes = recorded_outcomes(&entries);
        let recorded: Recorded = Arc::new(Mutex::new(outcomes));
        let server = server_for(&hello["result"], &recorded);
        let (connection, lines) = server.connect();
        let mut answers: HashMap<String, Value> = HashMap::new();
        for (from, message) in &entries {
            if from == "client" {
                let line = connection
                    .answer(message.to_string().as_bytes())
                    .expect("answer");
                let answer: Value = serde_json::from_str(&line).expect("json");
                answers.insert(answer["id"].to_string(), answer);
            } else if message.get("id").is_some() {
                let got = answers
                    .remove(&message["id"].to_string())
                    .expect("answered");
                if message["result"].get("board").is_some() {
                    same_hello(&got, message);
                } else {
                    assert_eq!(&got, message, "{}", path.display());
                }
            } else {
                let notification: Notification =
                    serde_json::from_value(message.clone()).expect("event");
                let event: Event = notification.event;
                assert_eq!(server.notify(event), 1, "{message}");
                let line = lines.try_recv().expect("the event");
                assert_eq!(
                    serde_json::from_str::<Value>(&line).expect("json"),
                    *message
                );
            }
        }
        assert!(
            answers.is_empty(),
            "{}: unanswered {answers:?}",
            path.display()
        );
        // Outcomes of methods the server lists were all asked for (the others: hello, method not found).
        let listed = hello["result"]["methods"].as_array().expect("methods");
        let left = recorded.lock().expect("lock");
        let asked = |method: &String, queue: &VecDeque<Value>| {
            method == "session.hello"
                || !listed.contains(&Value::from(method.as_str()))
                || queue.is_empty()
        };
        assert!(
            left.iter().all(|(method, queue)| asked(method, queue)),
            "{left:?}"
        );
    }
}
