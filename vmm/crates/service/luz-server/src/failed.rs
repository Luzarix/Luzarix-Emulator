// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a failed run leaves behind, kept so that a restart does not wipe it (ADR 0046): `failed/<time>/` in the device
//! folder, the last `KEPT` of them.

use std::fs;
use std::io;
use std::path::Path;

use luz_platform::log_file;

/// The folder in the device folder that holds them.
pub const FOLDER: &str = "failed";
const KEPT: usize = 3;
/// How much of the end of a log is kept.
const LOG_BYTES: u64 = 8 << 20;
/// The files of a run that say what happened.
const FILES: [&str; 8] = [
    "exit.json",
    "runtime.err",
    "runtime.jsonl",
    "crosvm.log",
    "crosvm-crash.log",
    "serial.log",
    "logcat.log",
    "luz-net.log",
];

/// Copies the files of the run that just ended into `failed/<at_ms>/` and removes the oldest beyond `KEPT`.
/// A file that cannot be copied is left out: the trace must never stand in the way of the restart.
pub fn keep(device_dir: &Path, at_ms: u64) {
    let folder = device_dir.join(FOLDER);
    // A fixed width keeps the order of the names the order of the times.
    let run = folder.join(format!("{at_ms:013}"));
    if fs::create_dir_all(&run).is_err() {
        return;
    }
    for name in FILES {
        let _ = copy_end(&device_dir.join(name), &run.join(name), LOG_BYTES);
    }
    if let Some(dump) = newest_dump(device_dir) {
        let _ = fs::copy(device_dir.join(&dump), run.join(&dump));
    }
    remove_oldest(&folder);
}

/// Copies the last `limit` bytes of `from`, of a log over both its parts.
fn copy_end(from: &Path, to: &Path, limit: u64) -> io::Result<()> {
    fs::write(to, log_file::end(from, limit)?.bytes)
}

/// The newest minidump of crosvm, if it wrote any.
fn newest_dump(device_dir: &Path) -> Option<String> {
    let entries = fs::read_dir(device_dir).ok()?;
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let dump = name.starts_with("crosvm-crash-") && name.ends_with(".dmp");
            let at = entry.metadata().ok()?.modified().ok()?;
            dump.then_some((at, name))
        })
        .max()
        .map(|(_, name)| name)
}

fn remove_oldest(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut runs: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    runs.sort();
    for run in runs.iter().take(runs.len().saturating_sub(KEPT)) {
        let _ = fs::remove_dir_all(run);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_runs_stay_with_their_files() {
        let device = std::env::temp_dir().join(format!("luz-failed-{}", std::process::id()));
        fs::create_dir_all(&device).unwrap();
        fs::write(device.join("exit.json"), "{}").unwrap();
        fs::write(device.join("crosvm-crash-1.dmp"), "MDMP").unwrap();
        for at in [5, 40, 300, 2000] {
            keep(&device, at);
        }
        let mut runs: Vec<_> = fs::read_dir(device.join(FOLDER))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        runs.sort();
        assert_eq!(runs, ["0000000000040", "0000000000300", "0000000002000"]);
        let last = device.join(FOLDER).join("0000000002000");
        assert!(last.join("exit.json").is_file() && last.join("crosvm-crash-1.dmp").is_file());
        copy_end(&last.join("crosvm-crash-1.dmp"), &device.join("end"), 2).unwrap();
        assert_eq!(fs::read(device.join("end")).unwrap(), b"MP");
        fs::remove_dir_all(&device).unwrap();
    }

    #[test]
    fn a_log_that_was_turned_is_kept_with_its_previous_part() {
        let device = std::env::temp_dir().join(format!("luz-failed-parts-{}", std::process::id()));
        fs::create_dir_all(&device).unwrap();
        let log = device.join("logcat.log");
        fs::write(log_file::previous(&log), "before\n").unwrap();
        fs::write(&log, "after\n").unwrap();
        keep(&device, 7);
        let kept = device.join(FOLDER).join("0000000000007").join("logcat.log");
        assert_eq!(fs::read_to_string(kept).unwrap(), "before\nafter\n");
        fs::remove_dir_all(&device).unwrap();
    }
}
