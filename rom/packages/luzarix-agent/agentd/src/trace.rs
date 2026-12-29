// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A recording of what Android does (ADR 0045), made by the image's own `perfetto`, one at a time:
//!
//! - `trace.begin {duration_ms, categories?}` → `{session, boot_ns}`: 1 to 60 s; the categories are those of
//!   `trace_config`, all of them without the member.
//! - `trace.state {session}` → `{done, boot_ns}`: `boot_ns` is the guest's boot time at the answer, the clock of the
//!   recording. A recording that failed is told as an error.
//! - `trace.read {session, offset}` → `{data, eof}`: at most 256 KiB, base64.
//! - `trace.end {session}`: stops it when it still runs and removes the file.
//!
//! A recording nobody asks for during [`IDLE`] is ended: a host that went leaves nothing running.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::ops::Outcome;
use crate::staging::{self, PART_LIMIT, invalid};
use crate::trace_config;

const PROGRAM: &str = "/system/bin/perfetto";
const FOLDER: &str = "/data/luzarix/trace";
const IDLE: Duration = Duration::from_secs(30);
const DURATION_MS: std::ops::RangeInclusive<u64> = 1_000..=60_000;
/// What stays free on `/data` beside the recording.
const SPARE: u64 = 64 * 1024 * 1024;

struct Recording {
    session: u64,
    child: Child,
    folder: PathBuf,
    touched: Instant,
}

impl Recording {
    fn output(&self) -> PathBuf {
        self.folder.join("trace")
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // The tracing service ends a session whose client is gone.
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

struct Recorder {
    current: Mutex<Option<Recording>>,
}

static RECORDER: Recorder = Recorder { current: Mutex::new(None) };

fn internal(error: std::io::Error) -> (&'static str, String) {
    ("internal_error", error.to_string())
}

/// The guest's boot time, the clock of perfetto's recordings.
fn boot_ns() -> u64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `now` is a valid buffer for the call; on failure it stays zero.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut now) };
    now.tv_sec as u64 * 1_000_000_000 + now.tv_nsec as u64
}

/// Starts `program` with the configuration on its input and the recording on its output.
fn start(program: &Path, folder: &Path, config: &str) -> std::io::Result<Child> {
    // What an agent that was stopped left; there is no other recording while this is called.
    let _ = fs::remove_dir_all(folder);
    fs::create_dir_all(folder)?;
    let mut child = Command::new(program)
        .args(["--txt", "-c", "-", "-o", "-"])
        .stdin(Stdio::piped())
        .stdout(File::create(folder.join("trace"))?)
        .stderr(File::create(folder.join("errors"))?)
        .spawn()?;
    let written = match child.stdin.take() {
        Some(mut input) => input.write_all(config.as_bytes()),
        None => Ok(()),
    };
    if let Err(error) = written {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok(child)
}

impl Recorder {
    fn lock(&self) -> MutexGuard<'_, Option<Recording>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn reap(&self, idle: Duration) {
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|recording| recording.touched.elapsed() >= idle) {
            *slot = None;
        }
    }

    fn begin(&self, params: &Value, program: &Path, folder: &Path) -> Outcome {
        let duration_ms = staging::number(params, "duration_ms")?;
        if !DURATION_MS.contains(&duration_ms) {
            return Err(invalid("duration_ms must be 1000 to 60000"));
        }
        let config = trace_config::text(duration_ms, &trace_config::categories(params)?);
        if !program.exists() {
            return Err(("not_supported", "the image has no perfetto".to_owned()));
        }
        self.reap(IDLE);
        let mut slot = self.lock();
        if slot.is_some() {
            return Err(("busy", "another trace is being recorded".to_owned()));
        }
        let parent = folder.parent().unwrap_or(folder);
        fs::create_dir_all(parent).map_err(internal)?;
        staging::room(parent, trace_config::SIZE_LIMIT, SPARE)?;
        let child = start(program, folder, &config).map_err(internal)?;
        let session = staging::next_session();
        *slot = Some(Recording { session, child, folder: folder.to_owned(), touched: Instant::now() });
        Ok(json!({"session": session, "boot_ns": boot_ns()}))
    }

    /// Does `work` with the recording of `params`; a recording it fails on is gone.
    fn with(&self, params: &Value, work: impl FnOnce(&mut Recording) -> Outcome) -> Outcome {
        let session = staging::number(params, "session")?;
        let mut slot = self.lock();
        let recording = slot.as_mut().filter(|recording| recording.session == session)
            .ok_or(("not_found", "no such trace".to_owned()))?;
        recording.touched = Instant::now();
        let outcome = work(recording);
        if outcome.as_ref().is_err_and(|(kind, _)| *kind == "internal_error") {
            *slot = None;
        }
        outcome
    }

    fn state(&self, params: &Value) -> Outcome {
        self.with(params, |recording| match recording.child.try_wait().map_err(internal)? {
            Some(status) if !status.success() => {
                let errors = fs::read(recording.folder.join("errors")).unwrap_or_default();
                let errors = String::from_utf8_lossy(&errors);
                let last = errors.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default();
                Err(("internal_error", format!("perfetto: {status}: {}", last.trim())))
            }
            ended => Ok(json!({"done": ended.is_some(), "boot_ns": boot_ns()})),
        })
    }

    fn read(&self, params: &Value) -> Outcome {
        let offset = staging::number(params, "offset")?;
        self.with(params, |recording| {
            if recording.child.try_wait().map_err(internal)?.is_none() {
                return Err(("vm_state", "the trace is still being recorded".to_owned()));
            }
            let mut file = File::open(recording.output()).map_err(internal)?;
            let size = file.metadata().map_err(internal)?.len();
            file.seek(SeekFrom::Start(offset.min(size))).map_err(internal)?;
            let mut data = Vec::with_capacity(PART_LIMIT);
            file.take(PART_LIMIT as u64).read_to_end(&mut data).map_err(internal)?;
            let eof = offset.saturating_add(data.len() as u64) >= size;
            Ok(json!({"data": crate::package::base64(&data), "eof": eof}))
        })
    }

    fn end(&self, params: &Value) -> Outcome {
        let session = staging::number(params, "session")?;
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|recording| recording.session == session) {
            *slot = None;
        }
        Ok(json!({}))
    }
}

pub fn reap() {
    RECORDER.reap(IDLE);
}

pub fn begin(params: &Value) -> Outcome {
    RECORDER.begin(params, Path::new(PROGRAM), Path::new(FOLDER))
}

pub fn state(params: &Value) -> Outcome {
    RECORDER.state(params)
}

pub fn read(params: &Value) -> Outcome {
    RECORDER.read(params)
}

pub fn end(params: &Value) -> Outcome {
    RECORDER.end(params)
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
