// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Preparations that do not come to their end: two clients, cancelling, a client that goes, failures, the end of the
//! service and what a crashed one left.

use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use luz_api_client::Client;
use luz_library::images;
use luz_library::records::DeviceRecord;
use luz_runner::fake::FakeRuntime;
use luz_runner::runtime::{Launch, Runtime};
use serde_json::json;

use crate::common::{Setup, config, kind, service, service_with};
use crate::{IMAGE, WAIT, client, create, image, kept, starts};

/// Starts preparing on a thread of its own and waits until it reports at least `percent` of `stage`.
fn preparing(setup: &Setup, stage: &str, percent: u64) -> (thread::JoinHandle<String>, Client) {
    let watcher = client(setup, "watcher/1");
    let asking = client(setup, "luzctl/0.1.0");
    let call = thread::spawn(move || kind(asking.call("images.prepare", image())));
    watcher
        .wait_for(WAIT, |event, params| {
            event == "image.prepare_progress"
                && params["stage"] == stage
                && params["percent"].as_u64() >= Some(percent)
        })
        .expect("the stage is reached");
    (call, watcher)
}

#[test]
fn one_preparation_per_image_that_any_client_cancels() {
    let setup = service("prepare-two");
    starts(&setup, "never");
    let (call, manager) = preparing(&setup, "boot", 45);
    for method in ["images.prepare", "images.delete"] {
        assert_eq!(kind(manager.call(method, image())), "busy", "{method}");
    }
    assert_eq!(
        kind(manager.call("service.shutdown", Some(json!({})))),
        "busy"
    );
    let info = manager.call("service.info", None).unwrap();
    assert_eq!(info["devices"], json!({ "total": 0, "running": 0 }));
    // A device made meanwhile gets a port of its own, from the plain image.
    let device = create(&manager, "Phone", config(), None);
    assert_ne!(device["adb_port"], 7100);
    manager.call("images.prepare_cancel", image()).unwrap();
    assert_eq!(call.join().unwrap(), "cancelled");
    let over = manager.wait_for(WAIT, |event, _| event == "image.updated");
    assert!(over.expect("the end is told").1.get("prepared").is_none());
    assert!(kept(&setup).is_empty());
    assert_eq!(
        kind(manager.call("images.prepare_cancel", image())),
        "not_found"
    );
    // Nothing of it blocks the next try.
    starts(&setup, "");
    assert!(manager.call("images.prepare", image()).unwrap()["prepared"].is_object());
}

#[test]
fn a_preparation_ends_with_its_connection() {
    let setup = service("prepare-gone");
    starts(&setup, "never");
    let watcher = client(&setup, "watcher/1");
    let asking = client(&setup, "luzctl/0.1.0");
    let _ = asking.call_with_timeout("images.prepare", image(), Duration::from_millis(500));
    // Closing ends the reader, dropping closes the pipe itself.
    asking.close();
    drop(asking);
    let over = watcher.wait_for(WAIT, |event, _| event == "image.updated");
    assert!(over.is_some(), "the preparation goes on without its client");
    assert_eq!(kept(&setup), Vec::<String>::new());
}

#[test]
fn a_start_that_fails_or_a_device_that_does_not_power_off_leaves_nothing() {
    let setup = service("prepare-fails");
    let cli = client(&setup, "luzctl/0.1.0");
    for (how, expected) in [("fails", "not_supported"), ("stuck", "timeout")] {
        starts(&setup, how);
        assert_eq!(kind(cli.call("images.prepare", image())), expected, "{how}");
        assert!(kept(&setup).is_empty(), "{how}: {:?}", kept(&setup));
    }
    let images = cli.call("images.list", None).unwrap();
    assert!(images["images"][0].get("prepared").is_none());
}

#[test]
fn an_image_that_goes_away_while_android_is_still_busy_keeps_no_disk() {
    let setup = service("prepare-image-gone");
    starts(&setup, "busy");
    let begun = Instant::now();
    let (call, _watcher) = preparing(&setup, "settle", 0);
    fs::remove_file(setup.root.join("images").join(IMAGE).join("pack.json")).unwrap();
    assert_eq!(call.join().unwrap(), "not_found");
    assert!(begun.elapsed() >= Duration::from_secs(2), "it did not wait");
    assert!(kept(&setup).is_empty());
}

#[test]
fn the_end_of_the_service_cancels_a_preparation() {
    let setup = service("prepare-shutdown");
    starts(&setup, "never");
    let (call, watcher) = preparing(&setup, "boot", 45);
    let stop = Some(json!({ "stop_devices": true }));
    watcher.call("service.shutdown", stop).unwrap();
    assert_eq!(call.join().unwrap(), "cancelled");
    assert!(kept(&setup).is_empty());
}

#[test]
fn a_service_clears_away_what_a_crashed_one_left() {
    let id = "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35";
    let left = Arc::new(FakeRuntime::new("prepare-crash"));
    let runtime = left.clone();
    let mut pid = 0;
    let setup = service_with("prepare-crash", |root, settings| {
        let prepared = root.join("data").join("prepared");
        let work = prepared.join(format!(".work-{id}"));
        for folder in [
            &work,
            &prepared.join(".copy-a"),
            &prepared.join("android-9"),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        let record = DeviceRecord {
            id: id.into(),
            name: "Preparing".into(),
            labels: Default::default(),
            creator: "luzd".into(),
            created_at_ms: 0,
            config: serde_json::from_value(config()).unwrap(),
            adb_port: 7299,
            prepared: false,
        };
        let launch = Launch {
            record: &record,
            image: &images::find(&settings.images_dir, IMAGE).unwrap(),
            device_dir: work,
            layers: Vec::new(),
            cold: false,
            proxy: None,
            exit: None,
        };
        pid = runtime.launch(&launch).unwrap();
    });
    let deadline = Instant::now() + WAIT;
    while !kept(&setup).is_empty() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
    assert!(kept(&setup).is_empty(), "{:?}", kept(&setup));
    assert!(!left.alive(pid));
}
