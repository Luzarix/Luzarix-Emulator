// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The LVMP server core with in-memory clients: handshake, envelope errors, dispatch, the request-id cache and
//! event subscriptions (`docs/lvmp.md`).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use luz_control::protocol::types::common::{Arch, Empty};
use luz_control::protocol::types::vm::{ShutdownParams, StateChange};
use luz_control::protocol::{ErrorKind, ErrorObject, Event};
use luz_control::server::{Connection, MethodTable, Server, ServerInfo};
use serde_json::{Value, json};

const EVENTS: &[&str] = &["vm.state_changed", "vm.boot_completed"];

fn server(calls: &Arc<AtomicUsize>) -> Server {
    let mut table = MethodTable::new();
    let counter = calls.clone();
    table
        .add_plain("vm.stats", move || {
            Ok::<_, ErrorObject>(json!({"calls": counter.fetch_add(1, Ordering::SeqCst) + 1}))
        })
        .add_params("vm.shutdown", |params: ShutdownParams| {
            Ok::<_, ErrorObject>(json!({"timeout_ms": params.timeout_ms}))
        })
        .add_plain("vm.pause", || {
            Err::<Empty, _>(ErrorObject::new(ErrorKind::Busy, "a snapshot is running"))
        })
        .add_plain("vm.resume", || -> Result<Empty, ErrorObject> {
            panic!("resume broke")
        });
    let info = ServerInfo::new("luzvm/0.1.0", "lvb-x86-64-minimal", Arch::X86_64, EVENTS);
    Server::new(info, table)
}

fn call(connection: &Connection, message: Value) -> Value {
    let line = connection
        .answer(message.to_string().as_bytes())
        .expect("an answer");
    serde_json::from_str(&line).expect("JSON response")
}

fn request(id: u64, method: &str, params: Option<Value>) -> Value {
    let mut message =
        json!({"jsonrpc": "2.0", "id": id, "request_id": format!("r-{id}"), "method": method});
    if let Some(params) = params {
        message["params"] = params;
    }
    message
}

fn hello(connection: &Connection, versions: &[&str], events: &[&str]) -> Value {
    call(
        connection,
        request(
            0,
            "session.hello",
            Some(json!({"client": "test/1.0", "versions": versions, "events": events})),
        ),
    )
}

fn kind(response: &Value) -> &str {
    response["error"]["data"]["kind"].as_str().unwrap_or("none")
}

fn greeted(server: &Server) -> (Connection, Receiver<String>) {
    let (connection, lines) = server.connect();
    hello(&connection, &["1.0"], EVENTS);
    (connection, lines)
}

#[test]
fn hello_picks_the_highest_common_version_and_lists_methods() {
    let server = server(&Arc::default());
    let (connection, _lines) = server.connect();
    let result = hello(&connection, &["1.0", "1.11", "1.4"], &[])["result"].clone();
    assert_eq!(result["version"], "1.11");
    assert_eq!(result["server"], "luzvm/0.1.0");
    assert_eq!(result["board"], "lvb-x86-64-minimal");
    assert_eq!(result["arch"], "x86_64");
    assert_eq!(
        result["methods"],
        json!([
            "session.hello",
            "vm.pause",
            "vm.resume",
            "vm.shutdown",
            "vm.stats"
        ])
    );
    assert_eq!(result["events"], json!(EVENTS));
    let (other, _lines) = server.connect();
    assert_eq!(kind(&hello(&other, &["2.0"], &[])), "incompatible");
    assert!(!other.greeted());
}

#[test]
fn requests_before_hello_are_refused() {
    let server = server(&Arc::default());
    let (connection, _lines) = server.connect();
    for method in ["vm.stats", "vm.teleport"] {
        let response = call(&connection, request(1, method, None));
        assert_eq!(kind(&response), "invalid_request", "{method}");
        assert_eq!(response["id"], 1);
        assert_eq!(response["request_id"], "r-1");
    }
}

#[test]
fn envelope_and_dispatch_errors() {
    let server = server(&Arc::default());
    let (connection, _lines) = greeted(&server);
    let parse =
        serde_json::from_str::<Value>(&connection.answer(b"{").expect("answer")).expect("json");
    assert_eq!(kind(&parse), "parse_error");
    assert_eq!(parse["id"], Value::Null);
    assert_eq!(
        connection.answer(b"  \r"),
        None,
        "blank lines get no answer"
    );
    let no_request_id = json!({"jsonrpc": "2.0", "id": 4, "method": "vm.stats"});
    assert_eq!(kind(&call(&connection, no_request_id)), "invalid_request");
    assert_eq!(
        kind(&call(&connection, request(5, "vm.teleport", None))),
        "method_not_found"
    );
    assert_eq!(
        kind(&call(&connection, request(6, "vm.kill", None))),
        "method_not_found"
    );
    let bad = request(7, "vm.shutdown", Some(json!({"timeout_ms": "soon"})));
    assert_eq!(kind(&call(&connection, bad)), "invalid_params");
    let good = call(
        &connection,
        request(8, "vm.shutdown", Some(json!({"timeout_ms": 500}))),
    );
    assert_eq!(good["result"], json!({"timeout_ms": 500}));
    let panicked = call(&connection, request(9, "vm.resume", None));
    assert_eq!(kind(&panicked), "internal_error");
    assert_eq!(panicked["error"]["data"]["detail"], "resume broke");
    assert_eq!(
        kind(&call(&connection, request(10, "vm.pause", None))),
        "busy"
    );
    let too_long: Value = serde_json::from_str(&connection.refuse_too_long(5 << 20)).expect("json");
    assert_eq!(kind(&too_long), "invalid_request");
}

#[test]
fn a_repeated_request_id_is_answered_from_the_cache_on_any_connection() {
    let calls = Arc::new(AtomicUsize::new(0));
    let server = server(&calls);
    let (first, _a) = greeted(&server);
    let (second, _b) = greeted(&server);
    let mut retry = request(1, "vm.stats", None);
    assert_eq!(call(&first, retry.clone())["result"]["calls"], 1);
    retry["id"] = json!("again");
    let replay = call(&second, retry);
    assert_eq!(replay["result"]["calls"], 1, "not run again");
    assert_eq!(replay["id"], "again", "the replay answers the new id");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        call(&first, request(2, "vm.stats", None))["result"]["calls"],
        2
    );
}

#[test]
fn retryable_errors_are_not_kept() {
    let server = server(&Arc::default());
    let (connection, _lines) = greeted(&server);
    let busy = request(1, "vm.pause", None);
    assert_eq!(kind(&call(&connection, busy.clone())), "busy");
    assert_eq!(kind(&call(&connection, busy)), "busy");
}

#[test]
fn the_cache_forgets_after_its_time_to_live() {
    let calls = Arc::new(AtomicUsize::new(0));
    let table = {
        let counter = calls.clone();
        let mut table = MethodTable::new();
        table.add_plain("vm.stats", move || {
            Ok::<_, ErrorObject>(json!(counter.fetch_add(1, Ordering::SeqCst)))
        });
        table
    };
    let info = ServerInfo::new("luzvm/0.1.0", "b", Arch::X86_64, &[]);
    let server = Server::with_replies(info, table, 1, Duration::ZERO);
    let (connection, _lines) = greeted(&server);
    call(&connection, request(1, "vm.stats", None));
    std::thread::sleep(Duration::from_millis(5));
    call(&connection, request(1, "vm.stats", None));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn events_reach_only_the_clients_that_asked() {
    let server = server(&Arc::default());
    let (all, all_lines) = server.connect();
    hello(
        &all,
        &["1.0"],
        &["vm.state_changed", "vm.boot_completed", "vm.guest_panic"],
    );
    let (none, none_lines) = server.connect();
    hello(&none, &["1.0"], &[]);
    let (_silent, silent_lines) = server.connect();
    let stopped = Event::VmStateChanged(StateChange {
        state: luz_control::protocol::types::vm::VmState::Stopped,
        reason: None,
    });
    assert_eq!(server.notify(stopped), 1);
    let line = all_lines.try_recv().expect("an event");
    assert!(line.ends_with('\n'));
    let event: Value = serde_json::from_str(&line).expect("json");
    assert_eq!(
        event,
        json!({"jsonrpc": "2.0", "method": "vm.state_changed", "params": {"state": "stopped"}})
    );
    assert!(none_lines.try_recv().is_err());
    assert!(silent_lines.try_recv().is_err());
    drop(all);
    assert_eq!(server.clients(), 2);
}

#[test]
#[should_panic(expected = "not an LVMP method")]
fn the_table_takes_only_lvmp_methods() {
    MethodTable::new().add_plain("vm.teleport", || Ok::<_, ErrorObject>(Empty {}));
}

#[test]
fn handlers_get_the_clients_numbers_and_development_methods_are_answered() {
    let mut table = MethodTable::new();
    table
        .add_params("modem.signal.set", |params: Value| {
            Ok::<_, ErrorObject>(params)
        })
        .add_development("dev.counters", || Ok(json!({"sent": 1})));
    let info = ServerInfo::new("luzvm/0.1.0", "b", Arch::X86_64, &[]);
    let (connection, _lines) = greeted(&Server::new(info, table));
    let params = json!({"percent": 40.1});
    let signal = call(
        &connection,
        request(1, "modem.signal.set", Some(params.clone())),
    );
    assert_eq!(signal["result"], params);
    let counters = call(&connection, request(2, "dev.counters", None));
    assert_eq!(
        (&counters["id"], &counters["result"]),
        (&json!(2), &json!({"sent": 1}))
    );
    let unknown = call(&connection, request(3, "dev.nothing", None));
    assert_eq!(kind(&unknown), "method_not_found");
}

#[test]
fn a_watched_call_is_seen_from_its_start_to_its_end() {
    struct Running(Arc<AtomicUsize>);
    impl Drop for Running {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let running = Arc::new(AtomicUsize::new(0));
    let mut table = MethodTable::new();
    for name in ["vm.stats", "vm.status"] {
        let now = running.clone();
        table.add_plain(name, move || {
            Ok::<_, ErrorObject>(json!({"running": now.load(Ordering::SeqCst)}))
        });
    }
    let begun = running.clone();
    let begin = move || {
        begun.fetch_add(1, Ordering::SeqCst);
        Running(begun.clone())
    };
    table.watch_calls(|name| name == "vm.stats", begin);
    let info = ServerInfo::new("luzvm/0.1.0", "b", Arch::X86_64, EVENTS);
    let (client, _lines) = Server::new(info, table).connect();
    hello(&client, &["1.11"], &[]);
    let seen = |id, method| call(&client, request(id, method, None))["result"]["running"].clone();
    assert_eq!(
        (seen(1, "vm.stats"), seen(2, "vm.status")),
        (json!(1), json!(0))
    );
    assert_eq!(running.load(Ordering::SeqCst), 0);
}
