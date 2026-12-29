// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The run before this one: after a kill or a crash of the runtime crosvm's processes need seconds to end, more on
//! a loaded computer, and until then they hold the pipes and the disk this run opens.

use std::fs::OpenOptions;
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::pipe::open_names;

use crate::assemble::OS_DISK;
use crate::log::Log;
use crate::spec::DeviceSpec;

/// Longer than any end seen so far (14 s on a full computer).
const LONGEST: Duration = Duration::from_secs(45);
const LOOK_AGAIN: Duration = Duration::from_millis(100);

/// Waits until the processes of the run before are gone. It must be called before this run opens a pipe of its own.
pub(crate) fn wait_until_gone(spec: &DeviceSpec, log: &Log) {
    let began = Instant::now();
    let mut held = held_of(spec);
    if held.is_empty() {
        return;
    }
    while !held.is_empty() && began.elapsed() < LONGEST {
        thread::sleep(LOOK_AGAIN);
        held = held_of(spec);
    }
    let waited = began.elapsed().as_secs_f64();
    if held.is_empty() {
        log.info(&format!(
            "the processes of the run before ended after {waited:.1} s"
        ));
    } else {
        log.warn(&format!(
            "the run before still holds this after {waited:.1} s: {}",
            held.join(", ")
        ));
    }
}

/// The open pipes between the runtime and crosvm, and the disk when a process writes to it. The pipe of LVMP is not
/// among them: any client may hold it.
fn held_of(spec: &DeviceSpec) -> Vec<String> {
    let channels = spec.pipe_prefix();
    let network = spec.net_pipe();
    let network = network.trim_start_matches(r"\\.\pipe\");
    let mut held: Vec<String> = open_names()
        .into_iter()
        .filter(|name| name.starts_with(&channels) || name == network)
        .collect();
    if disk_in_use(spec) {
        held.push(OS_DISK.into());
    }
    held
}

/// Windows' `ERROR_SHARING_VIOLATION`: crosvm shares its writable disk for reading only.
fn disk_in_use(spec: &DeviceSpec) -> bool {
    let opened = OpenOptions::new().write(true).open(spec.file(OS_DISK));
    cfg!(windows) && opened.is_err_and(|error| error.raw_os_error() == Some(32))
}

#[cfg(all(test, windows))]
mod tests {
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;

    use super::*;

    #[test]
    fn a_disk_somebody_writes_to_is_held() {
        let folder = std::env::temp_dir().join(format!("luz-run-before-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let spec: DeviceSpec = serde_json::from_value(serde_json::json!({
            "uuid": format!("run-before-{}", std::process::id()), "name": "p", "device_dir": folder,
            "image_dir": folder, "crosvm": "crosvm.exe",
        }))
        .unwrap();
        assert!(held_of(&spec).is_empty(), "no disk yet");
        fs::write(spec.file(OS_DISK), "disk").unwrap();
        assert!(held_of(&spec).is_empty());
        let crosvm = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(1)
            .open(spec.file(OS_DISK))
            .unwrap();
        assert_eq!(held_of(&spec), [OS_DISK]);
        drop(crosvm);
        assert!(held_of(&spec).is_empty());
        fs::remove_dir_all(folder).unwrap();
    }
}
