// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The tombstone cases of `tests/runtime/test_health.py`.

use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::tests::{FakeAgent, scratch, watcher};
use crate::tombstone::TOMBSTONE;

fn age(path: &Path, seconds: u64) {
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds))
        .unwrap();
}

#[test]
fn tombstones_are_native_crashes_and_old_ones_are_skipped() {
    let folder = scratch("tombstones");
    let tombstones = folder.join("tombstones");
    fs::create_dir_all(&tombstones).unwrap();
    fs::write(tombstones.join("tombstone-1-0.txt"), TOMBSTONE).unwrap(); // an earlier run's
    let agent = FakeAgent::new();
    agent.0.lock().unwrap().unsupported = true;
    let (watcher, notes) = watcher(&folder, &agent);
    let fresh = tombstones.join("tombstone-2-0.txt");
    fs::write(&fresh, TOMBSTONE).unwrap();
    let proto = tombstones.join("tombstone-2-1.txt"); // the same crash as protobuf
    let mut bytes = vec![8u8, 3, 18];
    bytes.extend_from_slice(b"TLuzarix/luzarix_phone");
    bytes.extend_from_slice(&[0, 255, 254]);
    fs::write(&proto, bytes).unwrap();
    age(&fresh, 10);
    age(&proto, 10);
    watcher.poll();
    watcher.poll();
    let notes = notes.lock().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(
        (
            notes[0]["kind"].as_str(),
            notes[0]["process"].as_str(),
            notes[0]["count"].as_i64()
        ),
        (
            Some("native_crash"),
            Some("/system/bin/surfaceflinger"),
            Some(1)
        )
    );
    assert_eq!(notes[0]["reason"], "SIGABRT no suitable EGLConfig found");
}

#[test]
fn a_tombstone_still_arriving_waits() {
    let folder = scratch("arriving");
    let tombstones = folder.join("tombstones");
    fs::create_dir_all(&tombstones).unwrap();
    let agent = FakeAgent::new();
    let (watcher, notes) = watcher(&folder, &agent);
    let path = tombstones.join("tombstone-3-0.txt");
    fs::write(&path, TOMBSTONE).unwrap();
    watcher.poll();
    assert!(notes.lock().unwrap().is_empty());
    age(&path, 5);
    watcher.poll();
    assert_eq!(notes.lock().unwrap().len(), 1);
}
