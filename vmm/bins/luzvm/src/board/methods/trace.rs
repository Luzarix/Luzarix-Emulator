// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `agent.trace` (LVMP 1.12, ADR 0045): what Android does during some seconds, and beside it what the host does for the
//! device in the same time. The files stay in the device's folder `trace/`, those of the newest three recordings.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use luz_agent::Signal;
use luz_agent::trace::{Recording, TraceError};
use luz_control::protocol::types::trace::{TRACE_DURATION_MS, TraceParams, TraceResult};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;
use luz_platform::usage;
use serde_json::{Value, json};

use super::super::parts::Parts;
use super::super::power::processes;
use super::super::through_agent::viewers;
use super::super::viewers::Viewers;
use super::{invalid, transfer};

const FOLDER: &str = "trace";
const KEPT: usize = 3;
/// How often the host's side is noted.
const SAMPLE: Duration = Duration::from_millis(100);

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_params("agent.trace", move |params: TraceParams| {
        record(&device, &params)
    });
}

fn record(parts: &Parts, params: &TraceParams) -> Result<TraceResult, ErrorObject> {
    if !TRACE_DURATION_MS.contains(&params.duration_ms) {
        return Err(invalid("duration_ms must be 1000 to 60000"));
    }
    let Some(device) = parts.slot.get() else {
        let message = "the device has not started yet";
        return Err(ErrorObject::new(ErrorKind::VmState, message));
    };
    let duration = Duration::from_millis(params.duration_ms.into());
    let recording = Recording::begin(parts.agent.as_ref(), duration, &json!(params.categories))
        .map_err(transfer::agent_refusal)?;
    // The guest makes one recording at a time: from here on nobody else writes into the folder.
    let folder = device.spec.device_dir.join(FOLDER);
    let files = Files::new(&folder).map_err(not_written)?;
    let screen = viewers(&device.spec);
    let host = || sample(parts, &screen);
    let size_bytes = files.fill(&recording, &parts.stopping, &host)?;
    let path = |path: &Path| path.to_string_lossy().into_owned();
    Ok(TraceResult {
        trace: path(&files.trace),
        size_bytes,
        host: path(&files.host),
    })
}

/// What the host does for the device: the frames it got so far, the processor time its processes took so far, their
/// memory.
fn sample(parts: &Parts, screen: &Viewers) -> Value {
    let used = usage::of_processes(&processes(parts)).ok();
    json!({
        "frames": screen.frames(),
        "processor_ms": used.as_ref().map(|used| used.processor.as_millis() as u64),
        "resident_mib": used.map(|used| used.resident_bytes >> 20),
    })
}

fn not_written(error: io::Error) -> ErrorObject {
    let message = "the trace could not be written";
    ErrorObject::new(ErrorKind::InternalError, message).with_detail(error.to_string())
}

fn refusal(error: TraceError) -> ErrorObject {
    match error {
        TraceError::Stopped => ErrorObject::new(ErrorKind::VmState, "the device is stopping"),
        TraceError::Write(error) => not_written(error),
        TraceError::Agent(error) => transfer::agent_refusal(error),
    }
}

/// The two files of a recording.
struct Files {
    trace: PathBuf,
    host: PathBuf,
}

impl Files {
    /// The names of a new recording in `folder`, where only the newest others stay.
    fn new(folder: &Path) -> io::Result<Files> {
        fs::create_dir_all(folder)?;
        remove_old(folder, KEPT - 1)?;
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let made = since.unwrap_or_default().as_millis();
        Ok(Files {
            trace: folder.join(format!("{made}.perfetto-trace")),
            host: folder.join(format!("{made}.host.jsonl")),
        })
    }

    /// Notes the host's side while the guest records, then fetches the recording; its size. What fails leaves no files.
    fn fill(
        &self,
        recording: &Recording<'_>,
        stopping: &Signal,
        host: &(dyn Fn() -> Value + Sync),
    ) -> Result<u64, ErrorObject> {
        let filled = (|| {
            let ended = Signal::new();
            thread::scope(|scope| {
                let noted = scope.spawn(|| self.note_host(recording, &ended, host));
                let waited = recording.wait(stopping);
                ended.set();
                let noted = noted
                    .join()
                    .unwrap_or_else(|_| Err(io::ErrorKind::Other.into()));
                waited.and(noted.map_err(TraceError::Write))
            })?;
            let mut file = File::create(&self.trace).map_err(TraceError::Write)?;
            recording.save(&mut file)
        })();
        if filled.is_err() {
            let _ = fs::remove_file(&self.trace);
            let _ = fs::remove_file(&self.host);
        }
        filled.map_err(refusal)
    }

    /// One line now and one every [`SAMPLE`] until `ended`, each with the guest's boot time.
    fn note_host(
        &self,
        recording: &Recording<'_>,
        ended: &Signal,
        host: &(dyn Fn() -> Value + Sync),
    ) -> io::Result<()> {
        let mut file = BufWriter::new(File::create(&self.host)?);
        loop {
            let mut line = host();
            line["boot_ns"] = recording.boot_ns(Instant::now()).into();
            writeln!(file, "{line}")?;
            if ended.wait(SAMPLE) {
                return file.flush();
            }
        }
    }
}

/// Removes the files of all recordings but the newest `keep`: a name starts with the time it was made.
fn remove_old(folder: &Path, keep: usize) -> io::Result<()> {
    let mut found: Vec<(u128, PathBuf)> = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str());
        let made = name.and_then(|name| name.split('.').next()?.parse().ok());
        found.extend(made.map(|made| (made, path)));
    }
    let mut times: Vec<u128> = found.iter().map(|(made, _)| *made).collect();
    times.sort_unstable();
    times.dedup();
    let kept = &times[times.len().saturating_sub(keep)..];
    for (made, path) in &found {
        if !kept.contains(made) {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
