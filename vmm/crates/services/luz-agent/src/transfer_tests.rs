// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Transfers against stand-ins of the agent: the order of the calls, a cancel in the middle, a guest that goes away.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use super::{PART, Route, Source, TransferError, Watch, install, put};
use crate::client::{Agent, AgentClient};
use crate::error::AgentErrorKind;
use crate::key::AgentKey;
use crate::testing::{FakeAgent, Guest, GuestConnector, Reply, refused};

/// One agent for both ways.
fn route(agent: &dyn Agent) -> Route<'_> {
    Route {
        shared: agent,
        own: agent,
    }
}

fn source(name: &str, bytes: Vec<u8>) -> Source {
    Source {
        name: name.into(),
        size: bytes.len() as u64,
        bytes: Box::new(Cursor::new(bytes)),
    }
}

/// The shared session only starts and abandons a transfer: whoever waits for it waits for nothing long.
#[test]
fn bytes_and_the_commit_go_over_the_sessions_own() {
    let shared = FakeAgent::new(|_, _| Ok(json!({"session": 4})));
    let own = FakeAgent::new(|method, _| match method {
        "package.install_commit" => Err(refused("refused")),
        _ => Ok(json!({})),
    });
    let watch = Watch {
        cancelled: &AtomicBool::new(false),
        progress: &|_, _| {},
    };
    let route = Route {
        shared: shared.as_ref(),
        own: own.as_ref(),
    };
    let ended = install(route, vec![source("a.apk", vec![1])], &watch);
    assert!(matches!(ended, Err(TransferError::Agent(_))));
    assert_eq!(
        shared.methods(),
        ["package.install_begin", "package.install_abort"]
    );
    assert_eq!(
        own.methods(),
        ["package.install_write", "package.install_commit"]
    );
}

#[test]
fn the_files_of_an_app_go_in_order_and_are_committed() {
    let agent = FakeAgent::new(|method, _| {
        Ok(match method {
            "package.install_begin" => json!({"session": 4}),
            "package.install_commit" => json!({"package": "com.a"}),
            _ => json!({}),
        })
    });
    let told = Mutex::new(Vec::new());
    let progress = |name: &str, percent: u8| told.lock().unwrap().push((name.to_string(), percent));
    let watch = Watch {
        cancelled: &AtomicBool::new(false),
        progress: &progress,
    };
    let files = vec![
        source("base.apk", vec![1; PART + 1]),
        source("split.apk", vec![2; 3]),
    ];
    let done = install(route(agent.as_ref()), files, &watch).unwrap();
    assert_eq!(done, json!({"package": "com.a"}));
    let calls = agent.calls.lock().unwrap();
    let written: Vec<(Value, Value)> = calls
        .iter()
        .filter(|(method, _)| method == "package.install_write")
        .map(|(_, params)| (params["file"].clone(), params["size"].clone()))
        .collect();
    let first = (json!("0.apk"), json!(PART + 1));
    assert_eq!(written, [first.clone(), first, (json!("1.apk"), json!(3))]);
    assert_eq!(calls[0].1["size"], json!(PART + 4));
    assert_eq!(calls.last().unwrap().0, "package.install_commit");
    assert_eq!(told.lock().unwrap().last().unwrap().1, 100);
}

#[test]
fn a_cancel_in_the_middle_aborts_in_the_guest() {
    let cancelled = Arc::new(AtomicBool::new(false));
    let flag = cancelled.clone();
    let agent = FakeAgent::new(move |method, _| {
        if method == "file.put_write" {
            flag.store(true, Ordering::Release);
        }
        Ok(json!({"session": 1}))
    });
    let watch = Watch {
        cancelled: &cancelled,
        progress: &|_, _| {},
    };
    let file = source("a.bin", vec![0; 3 * PART]);
    let ended = put(route(agent.as_ref()), file, &watch);
    assert!(matches!(ended, Err(TransferError::Cancelled)), "{ended:?}");
    assert_eq!(
        agent.methods(),
        ["file.put_begin", "file.put_write", "file.put_abort"]
    );
}

#[test]
fn a_refusal_and_a_short_file_abort_too() {
    let agent = FakeAgent::new(|method, _| match method {
        "package.install_commit" => Err(refused("refused")),
        _ => Ok(json!({"session": 1})),
    });
    let watch = Watch {
        cancelled: &AtomicBool::new(false),
        progress: &|_, _| {},
    };
    let ended = install(
        route(agent.as_ref()),
        vec![source("a.apk", vec![1])],
        &watch,
    );
    let Err(TransferError::Agent(error)) = ended else {
        panic!("{ended:?}");
    };
    assert_eq!(error.kind, AgentErrorKind::Other("refused".into()));
    assert_eq!(agent.methods().last().unwrap(), "package.install_abort");
    let mut short = source("a.bin", vec![1, 2]);
    short.size = 3;
    let ended = put(route(agent.as_ref()), short, &watch);
    assert!(matches!(ended, Err(TransferError::Read(_))), "{ended:?}");
    assert_eq!(agent.methods().last().unwrap(), "file.put_abort");
}

#[test]
fn a_guest_that_goes_away_ends_the_transfer() {
    let key = AgentKey::generate().unwrap();
    let guest = Guest::new(*key.bytes(), |method, _| match method {
        "file.put_begin" => Reply::Result(json!({"session": 2})),
        _ => Reply::Hangup,
    });
    let client = AgentClient::new(Box::new(GuestConnector(guest)), key, Box::new(|_, _| {}));
    let watch = Watch {
        cancelled: &AtomicBool::new(false),
        progress: &|_, _| {},
    };
    let ended = put(route(&client), source("a.bin", vec![0; 5]), &watch);
    let Err(TransferError::Agent(error)) = ended else {
        panic!("{ended:?}");
    };
    assert_eq!(error.kind, AgentErrorKind::GuestUnavailable);
}
