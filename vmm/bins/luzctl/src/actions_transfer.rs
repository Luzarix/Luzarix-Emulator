// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device <d> install` and `put` (ADR 0032): `app.install` and `file.put` of a running device through `device.call`,
//! with `transfer.progress` on stderr. Ctrl-C sends `transfer.cancel` on a connection of its own and waits for the
//! answer of the transfer; a second Ctrl-C leaves at once.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, failure};
use crate::transfer_plan::{self, Job};

/// Longer than the service waits for a transfer, so that its answer is the one shown.
const TRANSFER_LIMIT: Duration = Duration::from_secs(31 * 60);
const POLL: Duration = Duration::from_millis(100);
/// Between two `transfer.cancel` that found no transfer yet.
const CANCEL_AGAIN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Install,
    Put,
}

/// What a transfer needs besides its connection.
pub struct Run<'a> {
    pub device: &'a str,
    pub kind: Kind,
    pub json: bool,
    /// Set by Ctrl-C.
    pub interrupted: Arc<AtomicBool>,
    /// The second connection, for `transfer.cancel`.
    pub reconnect: &'a (dyn Fn() -> Result<Client, RpcError> + Sync),
}

/// The command with Ctrl-C wired to a cancel.
pub fn command(
    client: &Client,
    device: &str,
    kind: Kind,
    files: &[String],
    json: bool,
) -> Result<Done, RpcError> {
    let interrupted = Arc::new(AtomicBool::new(false));
    let seen = interrupted.clone();
    // Without a handler Ctrl-C ends the program and the transfer goes on in the device.
    ctrlc::set_handler(move || {
        if seen.swap(true, Ordering::SeqCst) {
            std::process::exit(130);
        }
    })
    .map_err(|e| failure("internal_error", &format!("Ctrl-C cannot be watched: {e}")))?;
    let run = Run {
        device,
        kind,
        json,
        interrupted,
        reconnect: &crate::connect,
    };
    transfer(client, &run, files)
}

/// Runs the jobs of `files` one after another, printing each result; the first refusal ends the command.
pub fn transfer(client: &Client, run: &Run, files: &[String]) -> Result<Done, RpcError> {
    let files = absolute(files)?;
    let jobs = match run.kind {
        Kind::Install => {
            transfer_plan::installs(&files).map_err(|(kind, message)| failure(kind, &message))?
        }
        Kind::Put => transfer_plan::copies(&files),
    };
    let subscribe = json!({ "device": run.device, "events": ["transfer.progress"] });
    client.call("device.subscribe", Some(subscribe))?;
    for (index, job) in jobs.iter().enumerate() {
        if run.interrupted.load(Ordering::SeqCst) {
            return Err(failure("vm_state", "cancelled"));
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let request = format!("luzctl-{}-{nanos:x}-{index}", std::process::id());
        let result = one(client, run, job, &request)?;
        show(run, &result);
    }
    Ok(Done::shown())
}

fn absolute(files: &[String]) -> Result<Vec<PathBuf>, RpcError> {
    files
        .iter()
        .map(|file| {
            std::path::absolute(file)
                .map_err(|e| failure("invalid_params", &format!("{file}: {e}")))
        })
        .collect()
}

/// One call, watched for progress and for Ctrl-C.
fn one(client: &Client, run: &Run, job: &Job, request: &str) -> Result<Value, RpcError> {
    let paths: Vec<String> = job
        .files
        .iter()
        .map(|file| file.to_string_lossy().into_owned())
        .collect();
    let (method, params) = match run.kind {
        Kind::Install => ("app.install", json!({ "files": paths, "request": request })),
        Kind::Put => ("file.put", json!({ "file": paths[0], "request": request })),
    };
    let call = json!({ "device": run.device, "method": method, "params": params });
    let done = AtomicBool::new(false);
    let terminal = std::io::stderr().is_terminal();
    let mut written = false;
    let result = thread::scope(|scope| {
        scope.spawn(|| cancel_when_interrupted(run, request, &done));
        let result = client.call_watched(
            "device.call",
            Some(call),
            TRANSFER_LIMIT,
            &mut |event, payload| {
                if terminal && let Some(line) = progress(run.kind, request, event, payload) {
                    written = true;
                    write!(std::io::stderr(), "\r{line:<60}").ok();
                }
            },
        );
        done.store(true, Ordering::SeqCst);
        result
    });
    if written {
        writeln!(std::io::stderr()).ok();
    }
    result
}

/// The progress line of an event, when it is one of this transfer.
pub fn progress(kind: Kind, request: &str, event: &str, payload: &Value) -> Option<String> {
    let params = &payload["params"];
    if event != "device.event" || payload["event"] != "transfer.progress" || params["id"] != request
    {
        return None;
    }
    let name = params["name"].as_str().unwrap_or_default();
    let percent = params["percent"].as_u64().unwrap_or(0);
    Some(match kind {
        Kind::Put => format!("copying {name} {percent}%"),
        // Every byte is on the device; Android installs.
        Kind::Install if percent >= 100 => format!("installing {name}"),
        Kind::Install => format!("sending {name} {percent}%"),
    })
}

fn cancel_when_interrupted(run: &Run, request: &str, done: &AtomicBool) {
    let mut asked: Option<Instant> = None;
    while !done.load(Ordering::SeqCst) {
        let due = asked.is_none_or(|at| at.elapsed() >= CANCEL_AGAIN);
        if run.interrupted.load(Ordering::SeqCst) && due {
            asked = Some(Instant::now());
            let cancel = json!({ "device": run.device, "method": "transfer.cancel",
                "params": { "id": request } });
            let sent = (run.reconnect)().and_then(|c| c.call("device.call", Some(cancel)));
            if sent.is_ok() {
                return;
            }
        }
        thread::sleep(POLL);
    }
}

#[allow(clippy::print_stdout)]
fn show(run: &Run, result: &Value) {
    if run.json {
        println!(
            "{}",
            serde_json::to_string_pretty(result).unwrap_or_default()
        );
    } else {
        println!("{}", line(run.kind, result));
    }
}

fn line(kind: Kind, result: &Value) -> String {
    let of = |member: &str| result[member].as_str().unwrap_or_default();
    match kind {
        Kind::Put => format!("{} is in Download", of("name")),
        Kind::Install => {
            let did = if result["updated"] == true {
                "updated"
            } else {
                "installed"
            };
            let line = format!("{did} {} {}", of("package"), of("version_name"));
            line.trim_end().to_string()
        }
    }
}

#[cfg(test)]
#[path = "actions_transfer_tests.rs"]
mod tests;
