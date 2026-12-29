// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Saved states (ADR 0040): a suspended device goes on, a state that does not fit is refused, one that cannot be loaded
//! gives way to a boot, a snapshot is taken of a device that goes on.

use std::fs;

use luz_device::saved;
use serde_json::{Value, json};

use crate::cases::how_it_ended;
use crate::running::Run;

fn control_log(run: &Run) -> String {
    fs::read_to_string(run.root.join("control.log")).unwrap_or_default()
}

/// A device that was suspended after its boot.
fn suspended(how: &str) -> Run {
    let mut run = Run::start(how);
    let mut client = run.client();
    client.wait("vm.boot_completed", |_| true);
    let info = client.result("vm.suspend", json!({}));
    assert_eq!(info["memory"], true, "{info}");
    client.wait("vm.state_changed", |params| params["state"] == "stopped");
    assert_eq!(run.end(), 0);
    assert_eq!(control_log(&run), "suspend --full\nsnapshot take\n");
    assert!(run.spec.file("suspended/services/follower").is_file());
    assert_eq!(how_it_ended(&run), "stopped", "it was asked for");
    assert!(saved::waits(&run.spec));
    run
}

/// What `vm.status` tells of the state the start found, once Android runs; the device then powers off.
fn restored(run: &mut Run) -> Value {
    let mut client = run.client();
    if client.result("vm.status", json!({}))["boot_completed"] == false {
        client.wait("vm.boot_completed", |_| true);
    }
    let status = client.result("vm.status", json!({}));
    client.result("vm.shutdown", json!({"timeout_ms": 20_000}));
    assert_eq!(run.end(), 0);
    status["restored"].clone()
}

fn a_suspended_device_goes_on_once() {
    let mut run = suspended("saved-on").again(|spec| spec.adb_port = 7000);
    let state = restored(&mut run);
    assert_eq!(state["resumed"], true, "{state}");
    assert!(state["ready_ms"].is_u64());
    assert_eq!(run.told(), ["start", "attach", "booted", "stop"]);
    assert!(!saved::waits(&run.spec));
    assert!(!run.spec.file(".resuming").exists());
    let mut run = run.again(|_| {});
    assert!(restored(&mut run).is_null(), "an ordinary boot");
    run.finish("Android went on in");
}

fn a_state_of_another_configuration_is_refused_and_android_boots() {
    let mut run = suspended("saved-refused").again(|spec| spec.cpus = 4);
    let state = restored(&mut run);
    assert_eq!(state["resumed"], false, "{state}");
    let why = state["refused"].as_str().unwrap();
    assert!(why.contains("setting `cpus` changed"), "{why}");
    run.finish("the saved state was not used, Android boots");
}

fn a_state_that_cannot_be_loaded_gives_way_to_a_boot() {
    let run = suspended("saved-broken");
    fs::write(run.spec.file("suspended/machine/mem"), "a damaged Android").unwrap();
    let mut run = run.again(|_| {});
    assert_eq!(run.end(), 2);
    assert!(saved::load_failed(&run.spec.device_dir));
    let mut run = run.again(|_| {});
    let state = restored(&mut run);
    let why = state["refused"].as_str().unwrap();
    assert!(why.contains("crosvm ended with code 9"), "{why}");
    assert!(why.contains("failed to restore the memory"), "{why}");
    run.finish("the saved state could not be loaded");
}

fn a_snapshot_is_taken_while_the_device_goes_on() {
    let mut run = Run::start("saved-named");
    let mut client = run.client();
    client.wait("vm.boot_completed", |_| true);
    let wrong = client.call("snapshot.save", json!({"name": "../x"}));
    assert_eq!(wrong["error"]["data"]["kind"], "invalid_params");
    let info = client.result("snapshot.save", json!({"name": "clean"}));
    assert_eq!(
        (&info["name"], &info["memory"]),
        (&json!("clean"), &json!(true))
    );
    let list = client.result("snapshot.list", json!({}));
    assert_eq!(list["snapshots"], json!([info]));
    assert_eq!(
        control_log(&run),
        "suspend --full\nsnapshot take\nresume --full\n"
    );
    let loaded = client.call("snapshot.load", json!({"name": "clean"}));
    assert_eq!(loaded["error"]["data"]["kind"], "not_supported");
    client.result("vm.shutdown", json!({"timeout_ms": 20_000}));
    assert_eq!(run.end(), 0);
    let told = run.told();
    let at = |what: &str| told.iter().position(|line| line == what);
    let (stops, saved) = (at("stops"), at("saved (stands still)"));
    assert!(stops.is_some() && stops < saved && saved < at("went on"));
    // Back to it: the disk of then, and Android with it.
    fs::write(run.spec.file("os_disk.img"), "changed since").unwrap();
    saved::at_rest::load(&run.spec.device_dir, "clean").unwrap();
    assert_eq!(run.text("os_disk.img"), "kept from the first start");
    let mut run = run.again(|_| {});
    assert_eq!(restored(&mut run)["resumed"], true);
    assert!(
        luz_snapshot::find(&run.spec.device_dir, "clean").is_ok(),
        "loadable again"
    );
    run.finish("Android stood still for");
}

fn a_pack_without_the_feature_says_so() {
    let mut run = Run::start("unsaved");
    let mut client = run.client();
    client.wait("vm.boot_completed", |_| true);
    let refused = client.call("vm.suspend", json!({}));
    assert_eq!(
        refused["error"]["data"]["kind"], "not_supported",
        "{refused}"
    );
    client.result("vm.shutdown", json!({"timeout_ms": 20_000}));
    assert_eq!(run.end(), 0);
    run.finish("crosvm exited with 0");
}

/// Every case by its name.
pub const CASES: &[(&str, fn())] = &[
    (
        "a_suspended_device_goes_on_once",
        a_suspended_device_goes_on_once,
    ),
    (
        "a_state_of_another_configuration_is_refused_and_android_boots",
        a_state_of_another_configuration_is_refused_and_android_boots,
    ),
    (
        "a_state_that_cannot_be_loaded_gives_way_to_a_boot",
        a_state_that_cannot_be_loaded_gives_way_to_a_boot,
    ),
    (
        "a_snapshot_is_taken_while_the_device_goes_on",
        a_snapshot_is_taken_while_the_device_goes_on,
    ),
    (
        "a_pack_without_the_feature_says_so",
        a_pack_without_the_feature_says_so,
    ),
];
