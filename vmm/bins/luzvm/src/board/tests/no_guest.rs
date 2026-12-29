// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a device answers whose Android does not run, or has no mobile network.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::Board;

#[test]
fn a_device_that_has_not_started_takes_nothing_yet() {
    let board = Board::new("stats", json!({"mode": "none"}));
    assert_eq!(board.refusal("vm.stats", json!({})), "vm_state");
}

#[test]
fn turning_the_clipboard_and_the_reader_go_through_the_guest() {
    let board = Board::new("window", json!({"mode": "none"}));
    assert_eq!(
        board.refusal(
            "display.rotate",
            json!({"index": 1, "rotation": "landscape"})
        ),
        "not_found"
    );
    assert_eq!(
        board.refusal("biometric.touch", json!({"finger": 11})),
        "invalid_params"
    );
    let long = "x".repeat(262_145);
    assert_eq!(
        board.refusal("agent.clipboard.set", json!({"text": long})),
        "invalid_params"
    );
    for (method, params) in [
        ("display.rotate", json!({"rotation": "landscape"})),
        ("display.rotate", json!({"rotation": null})),
        ("agent.clipboard.get", Value::Null),
        ("agent.clipboard.set", json!({"text": "да"})),
        ("biometric.status", Value::Null),
        ("biometric.touch", json!({"finger": 10})),
    ] {
        assert_eq!(
            board.refusal(method, params),
            "guest_unavailable",
            "{method}"
        );
    }
}

#[test]
fn without_a_guest_or_a_mobile_network_the_errors_say_so() {
    let board = Board::new("wifi", json!({"mode": "wifi"}));
    let net = board.result("net.status", json!({}));
    assert_eq!(net["ssid"].as_str().map(str::len), Some(8));
    assert!(net["mobile"].is_null());
    for (method, params) in [
        ("modem.signal.set", json!({"percent": 40})),
        (
            "modem.call",
            json!({"operation": "incoming", "number": "123"}),
        ),
        ("net.stats", json!({})),
        ("net.proxy.set", json!({"upstream": null})),
    ] {
        assert_eq!(board.refusal(method, params), "not_supported", "{method}");
    }
    assert_eq!(
        board.refusal("net.proxy.set", json!({"upstream": {"kind": "ftp"}})),
        "invalid_params"
    );
    assert_eq!(board.result("agent.health", json!({}))["connected"], false);
    // Each of these waits for the agent's connection: one plain call, and one that keeps its choice for later.
    for (method, params) in [
        ("agent.ui.tree", Value::Null),
        ("net.conditions.set", json!({"preset": "edge"})),
    ] {
        assert_eq!(
            board.refusal(method, params),
            "guest_unavailable",
            "{method}"
        );
    }
    let conditions = board.result("net.conditions.status", json!({}));
    assert_eq!(conditions["choice"], "edge");
    assert_eq!(
        board.refusal("net.conditions.set", json!({"preset": "warp"})),
        "invalid_params"
    );
}

#[test]
fn an_image_without_the_agent_says_so_at_once() {
    let board = Board::of("no-agent", json!({"agent": false}));
    let start = Instant::now();
    for (method, params) in [
        ("agent.clipboard.get", Value::Null),
        ("agent.clipboard.set", json!({"text": "a"})),
        ("agent.ui.tree", Value::Null),
        ("agent.locale.set", json!({"locale": "de-DE"})),
        ("biometric.touch", json!({"finger": 10})),
        ("vm.time.sync", json!({})),
        ("net.conditions.set", json!({"preset": "edge"})),
    ] {
        let error = &board.ask(method, params)["error"]["data"];
        assert_eq!(error["kind"], "not_supported", "{method}: {error}");
        assert_eq!(error["detail"], "no_agent", "{method}: {error}");
    }
    let text = json!({"text": "да"});
    assert_eq!(board.refusal("input.text", text), "not_supported");
    assert_ne!(
        board.result("net.conditions.status", json!({}))["choice"],
        "edge",
        "a refused choice is not kept"
    );
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(board.result("agent.health", json!({}))["connected"], false);
}

#[test]
fn the_generation_of_the_modem_changes_without_the_agent() {
    let network = json!({"mode": "mobile", "mobile": {"operator": "25001"}});
    let board = Board::of(
        "no-agent-modem",
        json!({"agent": false, "network": network}),
    );
    let answer = board.result("modem.network.set", json!({"rat": "3g"}));
    assert_eq!(answer["rat"], "umts");
}
