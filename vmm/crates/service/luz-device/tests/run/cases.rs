// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The runs: a boot and a power-off, a kill, a lost GPU, a GPU that does not start, a start that fails.

use std::thread;
use std::time::Duration;

use luz_device::log::LOG_FILE;
use luz_platform::pipe::PipeListener;
use serde_json::{Value, json};

use crate::running::Run;

/// The reason in `exit.json`.
pub fn how_it_ended(run: &Run) -> String {
    let end: Value = serde_json::from_str(&run.text("exit.json")).unwrap();
    end["reason"].as_str().unwrap().to_string()
}

fn is_booted(params: &Value) -> bool {
    params["state"] == "running"
}

fn boots_and_powers_off() {
    let mut run = Run::start("power-off");
    let mut client = run.client();
    let state = client.wait("vm.state_changed", is_booted);
    assert_eq!(state["reason"], "sys.boot_completed");
    assert!(client.wait("vm.boot_completed", |_| true)["boot_ms"].is_u64());
    client.wait("vm.boot_progress", |progress| progress["percent"] == 100);
    let status = client.result("vm.status", json!({}));
    assert_eq!(status["state"], "running", "{status}");
    assert_eq!(status["graphics"]["mode"], "guest-cpu");
    assert_eq!(status["adb_port"], 6520);
    let displays = client.result("display.info", json!({}));
    assert_eq!(displays["displays"][0]["width"], 720);
    assert_eq!(displays["displays"][0]["rotation"], "portrait");
    let ring = client.result("display.frames", json!({"index": 0}));
    assert_eq!(ring["name"], format!("{}-0", run.spec.frame_ring()));
    let same = client.result("display.configure", json!({"refresh_hz": 60, "width": 720}));
    assert_eq!(same["refresh_hz"], 60);
    let other = client.call("display.configure", json!({"refresh_hz": 120}));
    assert_eq!(other["error"]["data"]["kind"], "not_supported");
    let missing = client.call("display.frames", json!({"index": 1}));
    assert_eq!(missing["error"]["data"]["kind"], "not_found");
    assert_eq!(
        client.result("vm.time.sync", json!({}))["offset_ms_before"],
        0,
        "a service's method"
    );
    client.result("vm.shutdown", json!({"timeout_ms": 20_000}));
    client.wait("vm.state_changed", |params| params["state"] == "stopped");
    assert_eq!(run.end(), 0);
    assert_eq!(run.told(), ["start", "attach", "booted", "stop"]);
    assert!(run.text("boot.json").contains("\"zygote\""));
    assert!(run.text("serial.log").contains("Linux version"));
    assert_eq!(how_it_ended(&run), "stopped");
    let console = run.text("crosvm.log");
    assert!(console.contains("su 0 reboot -p"), "{console}");
    run.finish("crosvm exited with 0");
}

fn without_root_the_console_uses_none() {
    let mut run = Run::start("no-root");
    let mut client = run.client();
    client.wait("vm.boot_completed", |_| true);
    client.result("vm.shutdown", json!({"timeout_ms": 20_000}));
    assert_eq!(run.end(), 0);
    let console = run.text("crosvm.log");
    assert!(console.contains("reboot -p"), "{console}");
    assert!(!console.contains("su 0"), "{console}");
    run.finish("crosvm exited with 0");
}

fn a_kill_ends_a_device_that_does_not_answer() {
    let mut run = Run::start("deaf");
    let mut client = run.client();
    client.wait("vm.state_changed", is_booted);
    client.result("vm.kill", json!({}));
    let stopped = client.wait("vm.state_changed", |params| params["state"] == "stopped");
    assert!(stopped.get("reason").is_none(), "{stopped}");
    assert_eq!(run.end(), 0);
    assert_eq!(how_it_ended(&run), "stopped");
    run.finish("crosvm exited with 1");
}

fn a_lost_gpu_is_the_known_cause_of_the_end() {
    let mut run = Run::start("gpu-lost");
    let mut client = run.client();
    client.wait("vm.state_changed", |params| params["reason"] == "gpu_lost");
    assert_eq!(run.end(), 3);
    let end: Value = serde_json::from_str(&run.text("exit.json")).unwrap();
    assert_eq!(end["reason"], "gpu_lost");
    assert_eq!(end["booted"], true);
    assert!(
        end["detail"]
            .as_str()
            .unwrap()
            .contains("Encountered device lost")
    );
    assert!(run.told().contains(&"loss".to_string()));
    run.finish("the host GPU was lost");
}

fn a_gpu_that_does_not_start_is_told_to_the_policy() {
    let mut run = Run::start("gpu-start-fails");
    assert_eq!(run.end(), 7);
    let end: Value = serde_json::from_str(&run.text("exit.json")).unwrap();
    assert_eq!(
        (&end["reason"], &end["booted"]),
        (&json!("vm_failed"), &json!(false))
    );
    let detail = end["detail"].as_str().unwrap();
    assert!(
        detail.contains("before Android had started: crosvm ended with code 7"),
        "{detail}"
    );
    assert!(run.text(LOG_FILE).contains(r#""level":"error""#));
    let told = run.told();
    let failure = told.last().unwrap();
    assert!(
        failure.starts_with("failure: crosvm ended with code 7: [ERROR rutabaga_gfx]"),
        "{told:?}"
    );
    run.finish("the GPU start failed");
}

fn a_crash_names_its_place() {
    let mut run = Run::start("crashes");
    assert_eq!(run.end(), 5);
    let end: Value = serde_json::from_str(&run.text("exit.json")).unwrap();
    assert_eq!(end["reason"], "vm_failed");
    let detail = end["detail"].as_str().unwrap();
    assert!(
        detail.contains("crosvm run-main (pid 7) crashed: 0xc0000005 at crosvm.exe+0x10"),
        "{detail}"
    );
    run.finish("crosvm exited with 5");
}

fn a_service_that_refuses_stops_the_start() {
    let mut run = Run::start("refused");
    assert_eq!(run.end(), 2);
    assert_eq!(run.told(), ["stop"]);
    run.finish("an upstream proxy needs luz-net");
}

/// After a kill or a crash of the runtime crosvm's processes end a little later, and with them their pipes.
fn a_start_waits_for_the_processes_of_the_run_before() {
    let held = format!(r"\\.\pipe\luzarix-run-again-{}-ttyS0", std::process::id());
    let held = PipeListener::bind(&held).unwrap();
    let mut run = Run::start("again");
    thread::sleep(Duration::from_millis(700));
    assert!(!run.text(LOG_FILE).contains("crosvm pid"));
    drop(held);
    let mut client = run.client();
    client.wait("vm.boot_completed", |_| true);
    client.result("vm.shutdown", json!({"timeout_ms": 20_000}));
    assert_eq!(run.end(), 0);
    run.finish("the processes of the run before ended after");
}

/// Every case by its name.
pub const CASES: [(&str, fn()); 8] = [
    (
        "a_start_waits_for_the_processes_of_the_run_before",
        a_start_waits_for_the_processes_of_the_run_before,
    ),
    ("a_crash_names_its_place", a_crash_names_its_place),
    ("boots_and_powers_off", boots_and_powers_off),
    (
        "without_root_the_console_uses_none",
        without_root_the_console_uses_none,
    ),
    (
        "a_kill_ends_a_device_that_does_not_answer",
        a_kill_ends_a_device_that_does_not_answer,
    ),
    (
        "a_lost_gpu_is_the_known_cause_of_the_end",
        a_lost_gpu_is_the_known_cause_of_the_end,
    ),
    (
        "a_gpu_that_does_not_start_is_told_to_the_policy",
        a_gpu_that_does_not_start_is_told_to_the_policy,
    ),
    (
        "a_service_that_refuses_stops_the_start",
        a_service_that_refuses_stops_the_start,
    ),
];
