// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The kept results of the check (`test_graphics_choice.py`) and the lost GPU (`test_gpu_loss.py`; reading
//! crosvm's log for the loss is the device's part).

mod common;

use common::*;
use luz_graphics::Gpu;
use luz_graphics::{
    ChildEnd, Mode, Resolution, cache, probe, record_failure, record_loss, resolve,
};
use serde_json::Value;

const MINUTE: i64 = 60 * 1000;

#[test]
fn the_check_is_kept_per_gpu_driver_and_build() {
    let folder = Folder::new();
    let device = folder.device(Mode::Auto);
    let host = FakeHost::of(vec![geforce()]);
    let run = |one: Gpu| probe::run(&host, &device.backend, &one, &device.cache, false);
    let first = run(gpu());
    let again = run(gpu());
    assert_eq!((first.ok, first.cached, again.cached), (true, false, true));
    assert_eq!(host.runs.borrow().len(), 1);
    let mut updated = gpu();
    updated.driver = "611.02".to_string(); // a new driver checks again
    run(updated);
    assert_eq!(host.runs.borrow().len(), 2);
    assert!(!probe::run(&host, &device.backend, &gpu(), &device.cache, true).cached);
    assert_eq!(host.runs.borrow().len(), 3);
    probe::record_failure(
        &host,
        &device.backend,
        &gpu(),
        &device.cache,
        "crosvm ended",
    );
    let failed = run(gpu());
    assert!(!failed.ok && failed.cached);
    assert_eq!(
        failed.error.as_deref(),
        Some("a device start failed: crosvm ended")
    );
}

#[test]
fn the_file_keeps_its_format() {
    let folder = Folder::new();
    let device = folder.device(Mode::Auto);
    let host = FakeHost::failing(vec![geforce()], "x\n\nVkResult -4\n");
    probe::run(&host, &device.backend, &gpu(), &device.cache, false);
    let text = std::fs::read_to_string(device.cache.join("graphics.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let key = cache::key(&gpu(), &device.backend).unwrap();
    assert!(key.starts_with("10de:2184:610.88:3:"), "{key}");
    let entry = &file[&key];
    assert_eq!(entry["ok"], false);
    assert_eq!(entry["error"], "x; VkResult -4");
    assert_eq!(entry["at_ms"], 1_000_000_000);
    assert_eq!(entry["ms"], 0);
    assert!(text.starts_with("{\n \""), "indented by one space: {text}");
}

#[test]
fn a_crash_is_kept_but_a_broken_check_is_not() {
    let folder = Folder::new();
    let device = folder.device(Mode::Auto);
    let host = FakeHost::of(vec![geforce()]);
    let key = cache::key(&gpu(), &device.backend).unwrap();
    let run = |end: ChildEnd| {
        *host.end.borrow_mut() = end;
        probe::run(&host, &device.backend, &gpu(), &device.cache, false)
    };
    let broken = run(ended(1, "", "No such subcommand"));
    assert!(!broken.ok);
    let missing = run(ChildEnd::NotStarted("not found".to_string()));
    assert_eq!(
        missing.error.as_deref(),
        Some("the check did not start: not found")
    );
    assert_eq!(cache::kept(&device.cache, &key), None);
    let crashed = run(ended(3_221_225_477, "start\n", ""));
    let code = "gfxstream ended with code 3221225477";
    assert_eq!(crashed.error.as_deref(), Some(code));
    assert_eq!(cache::kept(&device.cache, &key).unwrap()["ok"], false);
    let hung = probe::run(
        &{
            let host = FakeHost::of(vec![geforce()]);
            *host.end.borrow_mut() = ChildEnd::TimedOut;
            host
        },
        &device.backend,
        &gpu(),
        &device.cache,
        true,
    );
    assert_eq!(
        hung.error.as_deref(),
        Some("gfxstream did not start in 20 s")
    );
}

#[test]
fn one_reset_is_one_incident_for_all_devices() {
    let folder = Folder::new();
    let cache_dir = folder.device(Mode::Auto).cache;
    let start = 1_000_000_000;
    assert_eq!(cache::record_loss(&cache_dir, "card", start), 1);
    assert_eq!(cache::record_loss(&cache_dir, "card", start + 2_000), 1);
    assert_eq!(
        cache::record_loss(&cache_dir, "card", start + 5 * MINUTE),
        2
    );
    let later = cache::recent_losses(&cache_dir, "card", start + 31 * MINUTE);
    assert_eq!(later, [start + 5 * MINUTE]);
    assert!(cache::recent_losses(&cache_dir, "other", start + 6 * MINUTE).is_empty());
}

#[test]
fn auto_leaves_a_gpu_reset_three_times_but_an_explicit_gpu_stays() {
    let folder = Folder::new();
    let device = folder.device(Mode::Auto);
    let host = FakeHost::of(vec![geforce()]);
    let drawing = resolve(&host, &device).unwrap();
    for minute in [0, 5, 10] {
        host.now.set(2_000_000_000 + minute * MINUTE);
        record_loss(&host, &device, &drawing);
    }
    host.now.set(2_000_000_000 + 11 * MINUTE);
    let after = resolve(&host, &device).unwrap();
    assert_eq!(after.mode, Mode::GuestCpu);
    assert_eq!(
        after.fallback.as_deref(),
        Some("GeForce: the graphics card was reset 3 times in the last 30 minutes")
    );
    let explicit = resolve(&host, &folder.device(Mode::Gpu)).unwrap();
    assert_eq!(explicit.mode, Mode::Gpu);
    host.now.set(2_000_000_000 + 36 * MINUTE); // the first one aged out
    assert_eq!(resolve(&host, &device).unwrap().mode, Mode::Gpu);
}

#[test]
fn only_gpu_devices_count_losses_and_only_auto_keeps_a_failed_start() {
    let folder = Folder::new();
    let host = FakeHost::of(vec![geforce()]);
    let explicit = folder.device(Mode::Gpu);
    let drawing = resolve(&host, &explicit).unwrap();
    assert_eq!(record_loss(&host, &explicit, &drawing), 1);
    record_failure(&host, &explicit, &drawing, "ended"); // the user's own choice keeps nothing
    assert!(resolve(&host, &explicit).is_ok());
    let processor = Resolution {
        mode: Mode::GuestCpu,
        ..drawing.clone()
    };
    assert_eq!(record_loss(&host, &explicit, &processor), 0);
    let auto = folder.device(Mode::Auto);
    let drawing = resolve(&host, &auto).unwrap();
    record_failure(&host, &auto, &drawing, "ended");
    assert_eq!(resolve(&host, &auto).unwrap().mode, Mode::GuestCpu);
}
