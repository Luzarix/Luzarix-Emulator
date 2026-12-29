// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use std::ops::Deref;

use serde_json::json;

use super::*;
use crate::manifest::MANIFEST;
use crate::{
    MACHINE, Memory, Work, has_refusal, resuming_done, resuming_failed, suspended, take_refusal,
    take_suspended,
};

struct Device(PathBuf);

impl Drop for Device {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Deref for Device {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

fn device(name: &str) -> Device {
    let folder = std::env::temp_dir().join(format!("luz-snapshot-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(DISK), b"disk").unwrap();
    Device(folder)
}

/// A state with memory at `place`, saved at `at`.
fn save(device: &Path, place: Place, at: &str) -> Saved {
    let work = Work::begin(device, place).unwrap();
    fs::create_dir_all(work.folder().join(MACHINE).join("vcpu")).unwrap();
    fs::write(work.folder().join("machine/mem"), b"memory").unwrap();
    fs::write(work.folder().join("machine/vcpu/0"), b"registers").unwrap();
    let files = work.settle(MACHINE).unwrap();
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["machine/mem", "machine/vcpu/0"]);
    let (name, disk) = match place {
        Place::Suspended => (None, settled_disk(device).unwrap()),
        Place::Snapshot(name) => {
            fs::copy(device.join(DISK), work.folder().join(DISK)).unwrap();
            let disk = Disk {
                bytes: 4,
                modified_ms: None,
            };
            (Some(name.to_string()), disk)
        }
    };
    let machine = json!({"crosvm_sha256": "a", "host": {}, "settings": {}, "layers": [], "command_sha256": "b"});
    let manifest = Manifest {
        format_version: crate::FORMAT_VERSION,
        name,
        created_at: at.into(),
        luzvm: "0.1.0".into(),
        disk,
        memory: Some(Memory {
            guest_mib: 2048,
            machine: serde_json::from_value(machine).unwrap(),
            files,
        }),
    };
    work.finish(manifest).unwrap()
}

#[test]
fn snapshots_are_listed_found_replaced_and_deleted() {
    let device = device("list");
    assert!(list(&device).is_empty());
    save(&device, Place::Snapshot("second"), "2026-12-24T10:00:00Z");
    save(&device, Place::Snapshot("first"), "2026-12-24T09:00:00Z");
    // Of an attempt that never finished nothing is left, and nothing of it is listed.
    drop(Work::begin(&device, Place::Snapshot("half")).unwrap());
    let names = |device: &Path| -> Vec<String> {
        list(device).into_iter().map(|found| found.name).collect()
    };
    assert_eq!(names(&device), ["first", "second"]);
    save(&device, Place::Snapshot("first"), "2026-12-24T11:00:00Z");
    assert_eq!(names(&device), ["second", "first"], "saved anew");
    assert_eq!(
        find(&device, "first").unwrap().manifest.name.unwrap(),
        "first"
    );
    assert!(matches!(
        find(&device, "third"),
        Err(SnapshotError::NotFound(_))
    ));
    assert!(delete(&device, "first").unwrap());
    assert!(!delete(&device, "first").unwrap());
    assert_eq!(names(&device), ["second"]);
    let left = fs::read_dir(device.join(SNAPSHOTS)).unwrap().count();
    assert_eq!(left, 1, "no work folders");
}

#[test]
fn a_name_never_leaves_the_folder_of_the_snapshots() {
    let device = device("names");
    for name in [
        "",
        ".",
        "..",
        ".hidden",
        "a/b",
        "a\\b",
        "C:",
        "end.",
        "имя",
        &"a".repeat(65),
    ] {
        assert!(
            matches!(find(&device, name), Err(SnapshotError::Name(_))),
            "{name}"
        );
        assert!(
            matches!(delete(&device, name), Err(SnapshotError::Name(_))),
            "{name}"
        );
        assert!(
            Work::begin(&device, Place::Snapshot(name)).is_err(),
            "{name}"
        );
    }
    assert!(device.join(DISK).is_file());
}

#[test]
fn a_damaged_snapshot_and_one_of_another_format_say_so_and_stay_deletable() {
    let device = device("damaged");
    let cut = save(&device, Place::Snapshot("cut"), "2026-12-24T09:00:00Z").folder;
    fs::write(cut.join("machine/mem"), b"mem").unwrap();
    let refused = find(&device, "cut").unwrap_err();
    assert!(matches!(refused, SnapshotError::Damaged(_)));
    assert!(refused.to_string().contains("machine/mem"), "{refused}");
    let bare = save(&device, Place::Snapshot("bare"), "2026-12-24T09:00:00Z").folder;
    fs::remove_file(bare.join(DISK)).unwrap();
    assert!(matches!(
        find(&device, "bare"),
        Err(SnapshotError::Damaged(_))
    ));
    let later = save(&device, Place::Snapshot("later"), "2026-12-24T09:00:00Z").folder;
    fs::write(
        later.join(MANIFEST),
        r#"{"format_version": 2, "unknown": 1}"#,
    )
    .unwrap();
    let refused = find(&device, "later").unwrap_err();
    assert!(matches!(refused, SnapshotError::Incompatible(_)));
    assert!(refused.to_string().contains("format 2"), "{refused}");
    let found = list(&device);
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|entry| entry.saved.is_err()));
    for name in ["cut", "bare", "later"] {
        assert!(delete(&device, name).unwrap());
    }
}

#[test]
fn a_suspended_state_is_taken_once_and_only_with_its_disk() {
    let device = device("suspended");
    assert!(take_suspended(&device).is_none());
    save(&device, Place::Suspended, "2026-12-24T09:00:00Z");
    assert!(suspended(&device).is_some());
    let taken = take_suspended(&device).unwrap().unwrap();
    assert!(taken.folder.join("machine/mem").is_file());
    assert!(take_suspended(&device).is_none(), "never a second time");
    resuming_done(&device).unwrap();
    assert!(!taken.folder.exists());
    save(&device, Place::Suspended, "2026-12-24T09:00:00Z");
    fs::write(device.join(DISK), b"disk, written again").unwrap();
    let refused = take_suspended(&device).unwrap().unwrap_err();
    assert!(refused.to_string().contains("disk changed"), "{refused}");
    assert!(take_suspended(&device).is_none(), "nor after a refusal");
    resuming_failed(&device, "it did not answer").unwrap();
    assert!(has_refusal(&device));
    assert_eq!(take_refusal(&device).as_deref(), Some("it did not answer"));
    assert!(take_refusal(&device).is_none(), "said once");
}
