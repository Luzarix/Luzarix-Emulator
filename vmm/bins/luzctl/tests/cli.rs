// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A device's whole life from the command line, against a service in this process with a runtime without VMs
//! (`luz_runner::fake`); exit codes of the refusals.
#![cfg(windows)]

mod common;

use std::process::Command;

use common::{json, luzctl, service};
use serde_json::Value;

#[test]
fn a_device_s_whole_life() {
    let setup = service("life");
    let created = json(
        &setup,
        "devices create Phone --image android-17-x86_64-luz --keep-on --label team=qa",
    );
    assert_eq!(created["creator"], "luzctl");
    assert_eq!(created["config"]["display"]["keep_on"], true);
    let (code, text) = luzctl(&setup, "devices list");
    assert_eq!(code, 0);
    assert!(
        text.starts_with("NAME   STATE    ADB   CREATOR  IMAGE"),
        "{text}"
    );
    let running = json(&setup, "devices start Phone --wait");
    assert_eq!(running["state"], "running");
    assert_eq!(running["boot_ms"], 200);
    // The setup asks about running devices at this exit code (`SERVICE_BUSY` in the Manager's `hooks.nsh`).
    assert_eq!(luzctl(&setup, "service stop").0, 9);
    assert_eq!(luzctl(&setup, "device Phone tap 100 200"), (0, "ok".into()));
    assert_eq!(luzctl(&setup, "device Phone swipe 600 700 100 700").0, 0);
    assert_eq!(luzctl(&setup, "device Phone key KEY_HOME").0, 0);
    let status = json(&setup, "device Phone call vm.status");
    assert_eq!(status["boot_completed"], false);
    let edited = json(&setup, "devices edit Phone --name Tablet");
    assert_eq!(edited["name"], "Tablet");
    let suspended = json(&setup, "devices suspend Tablet");
    assert_eq!(suspended["suspended"], true);
    assert!(luzctl(&setup, "devices list").1.contains("suspended"));
    let resumed = json(&setup, "devices start Tablet --wait");
    assert_eq!(resumed["restored"]["resumed"], true);
    let (code, saved) = luzctl(&setup, "snapshot save Tablet clean");
    assert_eq!(code, 0, "{saved}");
    assert!(luzctl(&setup, "snapshot list Tablet").1.contains("clean"));
    assert_eq!(luzctl(&setup, "snapshot delete Tablet none").0, 4);
    let stopped = json(&setup, "devices stop Tablet");
    assert_eq!(stopped["state"], "stopped");
    assert_eq!(
        luzctl(&setup, "devices rm Tablet"),
        (0, "deleted Tablet".into())
    );
    assert_eq!(
        json(&setup, "devices list")["devices"],
        serde_json::json!([])
    );
}

#[test]
fn exit_codes() {
    let setup = service("codes");
    assert_eq!(
        luzctl(&setup, "devices create Phone --image android-17-x86_64-luz").0,
        0
    );
    let cases = [
        ("devices create PHONE --image android-17-x86_64-luz", 5),
        ("devices create Other --image android-99", 4),
        ("device Ghost info", 4),
        ("device Phone call vm.status", 7),
        ("images import C:/nothing", 2),
        ("devices create", 2),
        (
            "devices create Safe --image android-17-x86_64-luz --power eco --no-root",
            8,
        ),
        ("profiles list", 0),
        ("teleport", 2),
    ];
    for (args, expected) in cases {
        let (code, text) = luzctl(&setup, args);
        assert_eq!(code, expected, "{args}: {text}");
    }
    let nobody = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_luzctl"))
            .args(args)
            .env("LUZD_ENDPOINT", r"\\.\pipe\luzctl-test-nobody")
            // One that is started all the same is seen: there is no such program.
            .env("LUZD_EXE", "no-luzd")
            .output()
            .expect("luzctl runs");
        let said = [output.stdout, output.stderr].concat();
        (
            output.status.code(),
            String::from_utf8_lossy(&said).trim().to_string(),
        )
    };
    assert_eq!(nobody(&["devices", "list"]).0, Some(3));
    let (code, said) = nobody(&["service", "status"]);
    assert_eq!(
        (code, said.as_str()),
        (Some(3), "luzctl: the service does not run (transport)")
    );
    let stopped = (Some(0), "the service does not run".to_string());
    assert_eq!(nobody(&["service", "stop"]), stopped);
}

#[test]
fn streams() {
    let setup = service("streams");
    assert_eq!(
        luzctl(&setup, "devices create Phone --image android-17-x86_64-luz").0,
        0
    );
    let whip = "streams start Phone http://127.0.0.1:9/whip";
    assert_eq!(luzctl(&setup, whip).0, 7, "a stopped device has no screen");
    assert_eq!(luzctl(&setup, "devices start Phone --wait").0, 0);
    assert_eq!(luzctl(&setup, "streams stop nope").0, 4);
    assert_eq!(
        luzctl(&setup, "streams start Ghost http://127.0.0.1:9/whip").0,
        4
    );
    assert_eq!(luzctl(&setup, "streams start Phone ftp://x/whip").0, 2);
    // The fake runtime publishes no frame ring: the stream ends at once because "the device stopped".
    let (code, text) = luzctl(&setup, &format!("--json {whip} --fps 15 --token secret"));
    assert_eq!(code, 7, "{text}");
    assert!(!text.contains("secret"), "{text}");
    let documents: Vec<Value> =
        serde_json::Deserializer::from_str(text.split("luzctl: ").next().unwrap_or_default())
            .into_iter::<Value>()
            .map(|document| document.expect("a JSON document per state"))
            .collect();
    let states: Vec<&Value> = documents.iter().map(|d| &d["state"]).collect();
    assert_eq!(
        states.first(),
        Some(&&serde_json::json!("connecting")),
        "{text}"
    );
    assert_eq!(states.last(), Some(&&serde_json::json!("ended")), "{text}");
    assert_eq!(documents[0]["fps"], 15);
    assert_eq!(
        documents.last().map(|d| &d["reason"]),
        Some(&serde_json::json!("device_stopped"))
    );
    let (code, text) = luzctl(&setup, "streams list");
    assert_eq!(code, 0);
    assert!(
        text.starts_with(
            "ID  DEVICE  STATE  SOURCE  CODEC  ENCODER  FPS  KBIT/S  SOUND  FRAMES  LATENCY  URL"
        ),
        "{text}"
    );
    assert_eq!(
        json(&setup, "streams list"),
        serde_json::json!({ "streams": [] })
    );
    assert_eq!(luzctl(&setup, "devices kill Phone").0, 0);
}
