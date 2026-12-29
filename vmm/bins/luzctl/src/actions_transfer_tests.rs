// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `install` and `put` against a scripted service: what is sent, and that Ctrl-C cancels and waits for the answer.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use luz_platform::pipe::{PipeListener, PipeStream};

use super::*;

/// The `device.call` params of every call, in the order they came.
type Calls = Arc<Mutex<Vec<Value>>>;

struct Script {
    endpoint: String,
    calls: Calls,
    interrupted: Arc<AtomicBool>,
}

/// A service that answers a transfer at once, or, with `held`, only after its `transfer.cancel`; it then presses
/// Ctrl-C itself.
fn service(tag: &str, held: bool) -> Script {
    let endpoint = format!(r"\\.\pipe\luzctl-transfer-{tag}-{}", std::process::id());
    let mut listener = PipeListener::bind(&endpoint).expect("endpoint");
    let calls: Calls = Arc::default();
    let interrupted = Arc::new(AtomicBool::new(false));
    let (cancel, cancelled) = mpsc::channel();
    let cancelled = Arc::new(Mutex::new(cancelled));
    let (seen, stop) = (calls.clone(), interrupted.clone());
    thread::spawn(move || {
        while let Ok(stream) = listener.accept() {
            let (seen, stop) = (seen.clone(), stop.clone());
            let (cancel, cancelled) = (cancel.clone(), cancelled.clone());
            let held = held.then_some((stop, cancel, cancelled));
            thread::spawn(move || serve(stream, &seen, held));
        }
    });
    Script {
        endpoint,
        calls,
        interrupted,
    }
}

type Held = (Arc<AtomicBool>, Sender<()>, Arc<Mutex<Receiver<()>>>);

fn serve(stream: PipeStream, calls: &Calls, held: Option<Held>) {
    let (reader, mut writer) = stream.split().expect("split");
    let mut send = |message: Value| {
        writer.write_all(format!("{message}\n").as_bytes()).ok();
    };
    let mut lines = BufReader::new(reader).lines();
    while let Some(Ok(line)) = lines.next() {
        let request: Value = serde_json::from_str(&line).expect("request");
        let params = request["params"].clone();
        let answer = json!({ "jsonrpc": "2.0", "id": request["id"], "result": {
            "package": "com.example", "version_name": "1.2", "updated": false, "name": "a (2).txt" } });
        if request["method"] != "device.call" {
            send(answer);
            continue;
        }
        calls.lock().expect("calls").push(params.clone());
        match (&held, params["method"].as_str()) {
            (Some((_, cancel, _)), Some("transfer.cancel")) => {
                send(answer);
                cancel.send(()).ok();
            }
            (Some((interrupted, _, cancelled)), _) => {
                interrupted.store(true, Ordering::SeqCst);
                let wait = cancelled
                    .lock()
                    .expect("cancel")
                    .recv_timeout(TRANSFER_LIMIT);
                assert!(wait.is_ok());
                send(json!({ "jsonrpc": "2.0", "id": request["id"], "error": {
                    "code": -32000, "message": "cancelled", "data": { "kind": "vm_state" } } }));
            }
            (None, _) => send(answer),
        }
    }
}

fn run(script: &Script, kind: Kind, files: &[&str]) -> Result<Done, RpcError> {
    let reconnect = || Client::connect_to(&script.endpoint, "test/1", &[], Duration::from_secs(5));
    let run = Run {
        device: "Phone",
        kind,
        json: false,
        interrupted: script.interrupted.clone(),
        reconnect: &reconnect,
    };
    let files: Vec<String> = files.iter().map(|f| (*f).to_string()).collect();
    transfer(&reconnect()?, &run, &files)
}

#[test]
fn the_files_go_as_absolute_paths_one_call_per_app() {
    let script = service("sent", false);
    run(
        &script,
        Kind::Install,
        &["base.apk", "split_x.apk", "b.apk"],
    )
    .unwrap();
    run(&script, Kind::Put, &["notes.txt"]).unwrap();
    let calls = script.calls.lock().unwrap();
    let methods: Vec<&str> = calls.iter().filter_map(|c| c["method"].as_str()).collect();
    assert_eq!(methods, ["app.install", "app.install", "file.put"]);
    let files = calls[0]["params"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    let put = calls[2]["params"]["file"].as_str().unwrap();
    assert!(std::path::Path::new(put).is_absolute() && put.ends_with("notes.txt"));
    assert_eq!(calls[0]["device"], "Phone");
    assert_ne!(calls[0]["params"]["request"], calls[1]["params"]["request"]);
}

#[test]
fn ctrl_c_cancels_the_transfer_and_waits_for_its_answer() {
    let script = service("cancel", true);
    let Err(error) = run(&script, Kind::Install, &["a.apk", "b.apk"]) else {
        panic!("the transfer was cancelled");
    };
    assert_eq!((&*error.kind, &*error.message), ("vm_state", "cancelled"));
    let calls = script.calls.lock().unwrap();
    assert_eq!(calls.len(), 2, "the second app is not sent: {calls:?}");
    assert_eq!(calls[1]["method"], "transfer.cancel");
    assert_eq!(calls[1]["params"]["id"], calls[0]["params"]["request"]);
}

#[test]
fn lines_of_progress_and_results() {
    let event = json!({ "device": "d", "event": "transfer.progress",
        "params": { "id": "r", "name": "a.apk", "percent": 100 } });
    let shown = |kind, id| progress(kind, id, "device.event", &event);
    assert_eq!(
        shown(Kind::Install, "r").as_deref(),
        Some("installing a.apk")
    );
    assert_eq!(shown(Kind::Put, "r").as_deref(), Some("copying a.apk 100%"));
    assert_eq!(shown(Kind::Put, "other"), None);
    let installed = json!({ "package": "com.a", "version_name": "", "updated": true });
    assert_eq!(line(Kind::Install, &installed), "updated com.a");
}
