// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The board's LVMP methods over an in-memory client: shapes of the contract, errors by kind, no guest.

mod camera;
mod no_guest;
mod sound;

use std::path::PathBuf;
use std::sync::Arc;

use luz_control::protocol::types::common::Arch;
use luz_control::server::{Connection, MethodTable, Server, ServerInfo};
use luz_device::log::Log;
use luz_device::spec::DeviceSpec;
use serde_json::{Value, json};

use super::parts::Parts;
use super::{DeviceSlot, methods};

struct Board {
    client: Connection,
    dir: PathBuf,
}

impl Drop for Board {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Board {
    fn new(name: &str, network: Value) -> Board {
        Board::with(name, network, "crosvm")
    }

    fn with(name: &str, network: Value, sound: &str) -> Board {
        Board::of(name, json!({"network": network, "sound": sound}))
    }

    /// A device with these members of its specification besides the usual ones.
    fn of(name: &str, members: Value) -> Board {
        let id = format!("board-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(&id);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the test folder");
        let mut spec = json!({"uuid": id, "name": "n", "device_dir": dir, "image_dir": "none",
            "crosvm": "none/crosvm.exe", "network": {"mode": "none"}, "keep_screen_on": true});
        for (member, value) in members.as_object().expect("an object") {
            spec[member] = value.clone();
        }
        let spec: DeviceSpec = serde_json::from_value(spec).expect("spec");
        let log = Log::new(&spec.device_dir, &spec.uuid);
        let net = luz_signals::network::resolve(&spec.device_dir, Some(&spec.network)).unwrap();
        let parts = Parts::open(&spec, &log, net, None, &DeviceSlot::default()).expect("parts");
        let mut table = MethodTable::new();
        methods::add(&mut table, &Arc::new(parts));
        let server = Server::new(ServerInfo::new("luzvm/test", "b", Arch::X86_64, &[]), table);
        let (client, _lines) = server.connect();
        let board = Board { client, dir };
        let hello = board.ask(
            "session.hello",
            json!({"versions": ["1.12"], "client": "test/1"}),
        );
        assert!(hello["result"]["version"].is_string(), "{hello}");
        board
    }

    fn ask(&self, method: &str, params: Value) -> Value {
        static ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let request = json!({"jsonrpc": "2.0", "id": id, "request_id": format!("r-{id}"), "method": method,
            "params": params});
        let line = self.client.answer(request.to_string().as_bytes());
        serde_json::from_str(&line.expect("an answer")).expect("JSON")
    }

    fn result(&self, method: &str, params: Value) -> Value {
        let answer = self.ask(method, params);
        assert!(answer["error"].is_null(), "{method}: {answer}");
        answer["result"].clone()
    }

    fn refusal(&self, method: &str, params: Value) -> String {
        let answer = self.ask(method, params);
        let kind = answer["error"]["data"]["kind"].as_str();
        kind.unwrap_or_else(|| panic!("{method}: {answer}")).into()
    }
}

#[test]
fn a_mobile_device_answers_its_signals_in_the_contracts_shapes() {
    let board = Board::new(
        "mobile",
        json!({"mode": "mobile", "mobile": {"operator": "25001"}}),
    );
    let net = board.result("net.status", json!({}));
    assert_eq!(net["mode"], "mobile");
    assert_eq!(net["mobile"]["operator"], "25001");
    assert_eq!(net["mobile"]["registered"], false);
    let battery = board.result(
        "battery.set",
        json!({"level": 42, "plugged": "ac", "auto": false}),
    );
    assert_eq!(
        (battery["level"].as_i64(), &battery["plugged"]),
        (Some(42), &json!("ac"))
    );
    assert_eq!(
        board.refusal("battery.set", json!({"plugged": "usb"})),
        "invalid_params"
    );
    let motion = board.result(
        "sensor.model.set",
        json!({"model": "walk", "heading_deg": 90}),
    );
    assert_eq!(motion["model"], "walk");
    board.result("sensor.set", json!({"sensor": "light", "values": [120.0]}));
    assert_eq!(
        board.result("sensor.model.status", json!({}))["pinned"],
        json!(["light"])
    );
    assert_eq!(
        board.refusal("sensor.set", json!({"sensor": "smell", "values": [1.0]})),
        "invalid_params"
    );
    board.result(
        "gnss.location.set",
        json!({"latitude": 55.75, "longitude": 37.61, "satellites": 2}),
    );
    assert_eq!(
        board.refusal("gnss.location.set", json!({"latitude": 91, "longitude": 0})),
        "invalid_params"
    );
    board.result("modem.signal.set", json!({"percent": 40}));
    assert_eq!(
        board.result("net.status", json!({}))["mobile"]["signal_percent"],
        json!(40.0)
    );
    board.result(
        "modem.sms.deliver",
        json!({"sender": "+79161234567", "text": "hi"}),
    );
}

#[test]
fn a_pinned_power_mode_is_reported_and_an_unknown_one_refused() {
    let board = Board::new("power", json!({"mode": "none"}));
    let pinned = board.result("vm.power_mode.set", json!({"mode": "eco"}));
    assert_eq!(
        (&pinned["pinned"], &pinned["floor"]),
        (&json!(true), &json!("performance"))
    );
    assert_eq!(pinned["mode"], "eco");
    assert_eq!(pinned["processor"], "usual");
    assert_eq!(
        board.refusal("vm.power_mode.set", json!({"mode": "turbo"})),
        "invalid_params"
    );
    assert_eq!(board.result("vm.health", json!({}))["issues"], json!([]));
}

#[test]
fn input_needs_a_pointer_that_is_down_and_a_key_of_the_board() {
    let board = Board::new("input", json!({"mode": "wifi"}));
    let event =
        |action: &str| json!({"events": [{"action": action, "pointer": 0, "x": 10, "y": 20}]});
    assert_eq!(
        board.refusal("input.touch", event("move")),
        "invalid_params"
    );
    board.result("input.touch", event("down"));
    board.result("input.touch", event("move"));
    board.result("input.touch", event("up"));
    assert_eq!(board.refusal("input.touch", event("up")), "invalid_params");
    board.result("input.key", json!({"key": "KEY_HOME", "action": "press"}));
    for (key, kind) in [
        ("KEY_POWER", "not_supported"),
        ("KEY_NOBODY", "not_supported"),
    ] {
        assert_eq!(
            board.refusal("input.key", json!({"key": key, "action": "press"})),
            kind
        );
    }
    // No crosvm took the pipe: the three batches above count as failed.
    let counters = board.result("dev.input_counters", json!({}));
    assert_eq!(counters, json!({"touch_sent": 0, "touch_failed": 3}));
    // Without the agent text goes through the keys, and what they cannot type is refused whole.
    let refused = board.ask("input.text", json!({"text": "да"}));
    assert_eq!(refused["error"]["data"]["kind"], "not_supported");
    assert_eq!(refused["error"]["data"]["detail"], "да");
}

#[test]
fn a_gamepad_is_there_when_the_device_has_one() {
    let held = json!({"buttons": ["BTN_A"], "axes": {"ABS_X": 0.5}});
    let without = Board::new("no-gamepad", json!({"mode": "none"}));
    assert_eq!(
        without.refusal("input.gamepad", held.clone()),
        "not_supported"
    );
    let board = Board::of("gamepad", json!({"gamepad": true}));
    board.result("input.gamepad", held);
    board.result("input.gamepad", json!({}));
    let unknown = json!({"buttons": ["BTN_NORTH"]});
    assert_eq!(board.refusal("input.gamepad", unknown), "invalid_params");
    let told = std::fs::read_to_string(board.dir.join("gamepad.json")).expect("the description");
    assert!(told.contains("Luzarix Gamepad"), "{told}");
}

#[test]
fn a_transfer_is_checked_here_before_the_guest_hears_of_it() {
    let board = Board::new("transfer", json!({"mode": "none"}));
    let file = board.dir.join("a.apk");
    std::fs::write(&file, b"PK\x03\x04").expect("a test file");
    let file = file.to_string_lossy().into_owned();
    assert_eq!(
        board.refusal("app.install", json!({"files": []})),
        "invalid_params"
    );
    assert_eq!(
        board.refusal("app.install", json!({"files": ["a.apk"]})),
        "invalid_params"
    );
    assert_eq!(
        board.refusal("transfer.cancel", json!({"id": "none"})),
        "not_found"
    );
    // A good file goes on to the agent, which this board does not have.
    for (method, params) in [
        ("app.install", json!({"files": [file]})),
        ("file.put", json!({"file": file})),
    ] {
        assert_eq!(
            board.refusal(method, params),
            "guest_unavailable",
            "{method}"
        );
    }
}
