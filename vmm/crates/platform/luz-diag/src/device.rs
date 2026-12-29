// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What of a device's folder goes into its bundle (`docs/diagnostics.md`). A file that is not there is not missed; one that
//! cannot be read is named with the reason, and the bundle is made without it.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::bundle::Bundle;
use crate::mask::Mask;
use crate::tail::{self, Tail};

/// Of each log.
const LOG_BYTES: u64 = 8 * 1024 * 1024;
const LARGEST_DUMP: u64 = 64 * 1024 * 1024;
const LARGEST_TRACE: u64 = 96 * 1024 * 1024;
const TOMBSTONES: usize = 10;

/// Logs the runtime writes.
const LOGS: &[&str] = &[
    "runtime.jsonl",
    "runtime.err",
    "crosvm.log",
    "kernel.log",
    "serial.log",
    "logcat.log",
    "luz-net.log",
];
/// Those that name the proxies the device had.
const PROXY_LOGS: &[&str] = &["runtime.jsonl", "luz-net.log"];
const CRASH_LOGS: &[&str] = &["exit.json", "crosvm-crash.log"];
const MODEM_LOG: &str = "modem.log";
const DUMP_START: &str = "crosvm-crash-";
/// Runs that failed before a restart, each with copies of its files in a folder named by its time (ADR 0046).
const FAILED: &str = "failed";
const FAILED_RUNS: usize = 3;

/// The folder of one device.
pub struct DeviceFolder<'a> {
    pub path: &'a Path,
    /// Its files are being written.
    pub running: bool,
    /// Whether the memory of a crashed process may go in.
    pub memory: bool,
}

impl DeviceFolder<'_> {
    /// Tells `mask` the proxies the device's logs name; to be called before anything is written.
    pub fn teach(&self, mask: &mut Mask) {
        for name in PROXY_LOGS {
            if let Ok(log) = self.tail(name) {
                mask.learn_log(&log.text);
            }
            // A run that failed can have had another proxy.
            for run in self.failed_runs() {
                if let Ok(log) = tail::read(&run.join(name), LOG_BYTES, false) {
                    mask.learn_log(&log.text);
                }
            }
        }
    }

    pub fn collect(&self, bundle: &mut Bundle, mask: &Mask) -> io::Result<()> {
        for name in LOGS {
            add_log(bundle, mask, &format!("logs/{name}"), self.tail(name))?;
        }
        if self.path.join(MODEM_LOG).is_file() {
            let reason = "it holds the numbers of the SIM and what was sent to them";
            bundle.leave_out(format!("logs/{MODEM_LOG}"), reason);
        }
        for name in CRASH_LOGS {
            // Written at once, the first without an end of its line.
            let whole = tail::read(&self.path.join(name), LOG_BYTES, false);
            add_log(bundle, mask, &format!("crash/{name}"), whole)?;
        }
        let mut dumps = BTreeSet::new();
        self.add_dump(bundle, self.path, "crash", &mut dumps)?;
        self.add_tombstones(bundle, mask)?;
        for run in self.failed_runs() {
            let place = format!("{FAILED}/{}", file_name(&run));
            for name in LOGS.iter().chain(CRASH_LOGS) {
                let whole = tail::read(&run.join(name), LOG_BYTES, false);
                add_log(bundle, mask, &format!("{place}/{name}"), whole)?;
            }
            self.add_dump(bundle, &run, &place, &mut dumps)?;
        }
        Ok(())
    }

    /// The folders of the newest failed runs, the newest first; none when the device has not failed.
    fn failed_runs(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(self.path.join(FAILED)) else {
            return Vec::new();
        };
        let of_a_time = |path: &PathBuf| file_name(path).bytes().all(|b| b.is_ascii_digit());
        let mut runs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && of_a_time(path))
            .collect();
        // The times have one width.
        runs.sort_by(|one, other| other.cmp(one));
        runs.truncate(FAILED_RUNS);
        runs
    }

    fn tail(&self, name: &str) -> io::Result<Tail> {
        tail::read(&self.path.join(name), LOG_BYTES, self.running)
    }

    /// The newest dump of `folder`; the older ones are of crashes the logs do not reach back to. `seen` has the names of
    /// those before: a failed run keeps a copy of the device's newest one, whichever run it is of.
    fn add_dump(
        &self,
        bundle: &mut Bundle,
        folder: &Path,
        place: &str,
        seen: &mut BTreeSet<String>,
    ) -> io::Result<()> {
        let is_dump = |name: &str| name.starts_with(DUMP_START) && name.ends_with(".dmp");
        let Some(dump) = newest(folder, is_dump).into_iter().next() else {
            return Ok(());
        };
        if !seen.insert(file_name(&dump)) {
            return Ok(());
        }
        let name = format!("{place}/{}", file_name(&dump));
        if !self.memory {
            let reason = "it is memory of the crashed process, asked for with `memory`";
            bundle.leave_out(name, reason);
            return Ok(());
        }
        add_file(bundle, &name, &dump, LARGEST_DUMP)
    }

    fn add_tombstones(&self, bundle: &mut Bundle, mask: &Mask) -> io::Result<()> {
        let all = newest(&self.path.join("tombstones"), |_| true);
        for path in all.iter().take(TOMBSTONES) {
            let name = format!("tombstones/{}", file_name(path));
            add_log(bundle, mask, &name, tail::read(path, LOG_BYTES, false))?;
        }
        if all.len() > TOMBSTONES {
            let reason = format!("only the newest {TOMBSTONES} of {} go in", all.len());
            bundle.leave_out("tombstones", reason);
        }
        Ok(())
    }
}

/// The lines of the service's log that name the device by its id.
pub fn add_service_log(bundle: &mut Bundle, mask: &Mask, log: &Path, id: &str) -> io::Result<()> {
    let Ok(all) = tail::read(log, LOG_BYTES, true) else {
        return Ok(());
    };
    let mut text = String::new();
    for line in all
        .text
        .split_inclusive('\n')
        .filter(|line| line.contains(id))
    {
        text.push_str(line);
    }
    if text.is_empty() {
        return Ok(());
    }
    bundle.add("logs/luzd.log", mask.text(text).as_bytes())
}

/// The files of a trace, as they are.
pub fn add_trace(bundle: &mut Bundle, files: &[PathBuf]) -> io::Result<()> {
    for path in files {
        add_file(
            bundle,
            &format!("trace/{}", file_name(path)),
            path,
            LARGEST_TRACE,
        )?;
    }
    Ok(())
}

fn add_log(bundle: &mut Bundle, mask: &Mask, name: &str, log: io::Result<Tail>) -> io::Result<()> {
    match log {
        Ok(log) => add_tail(bundle, mask, name, log),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => {
            bundle.leave_out(name, format!("it cannot be read: {error}"));
            Ok(())
        }
    }
}

fn add_tail(bundle: &mut Bundle, mask: &Mask, name: &str, log: Tail) -> io::Result<()> {
    if log.skipped > 0 {
        let reason = format!("its first {} are not in the bundle", size(log.skipped));
        bundle.leave_out(name, reason);
    }
    bundle.add(name, mask.text(log.text).as_bytes())
}

/// A file that is no text.
fn add_file(bundle: &mut Bundle, name: &str, path: &Path, largest: u64) -> io::Result<()> {
    let read = fs::metadata(path).and_then(|file| {
        if file.len() > largest {
            let sizes = format!("it has {}, more than {}", size(file.len()), size(largest));
            return Err(io::Error::other(sizes));
        }
        fs::read(path)
    });
    match read {
        Ok(content) => bundle.add(name, &content),
        Err(error) => {
            bundle.leave_out(name, error.to_string());
            Ok(())
        }
    }
}

/// The files of `folder` whose names pass `wanted`, the newest first.
fn newest(folder: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(&wanted))
        .filter_map(|entry| {
            let file = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some((file.modified().ok()?, entry.path()))
        })
        .collect();
    found.sort_by(|one, other| other.cmp(one));
    found.into_iter().map(|(_, path)| path).collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        1024..1_048_576 => format!("{} KiB", bytes >> 10),
        _ => format!("{} MiB", bytes >> 20),
    }
}

#[cfg(test)]
#[path = "device_tests.rs"]
mod tests;
