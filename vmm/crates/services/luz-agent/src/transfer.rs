// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Sending files into the guest (ADR 0032): an app's APKs into Android's installer (`package.install_*`), or one file
//! into Download (`file.put_*`), in parts of at most 256 KiB, with progress and cancellation. A transfer that does not
//! end well is abandoned in the guest.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::base64::encode;
use crate::client::Agent;
use crate::error::AgentError;

/// Bytes of a file in one call.
const PART: usize = 256 * 1024;
const CALL: Duration = Duration::from_secs(60);
/// The commit: Android verifies and compiles the app.
const COMMIT: Duration = Duration::from_secs(10 * 60);
const ABORT: Duration = Duration::from_secs(10);
const PROGRESS_EVERY: Duration = Duration::from_millis(500);

/// One file to send: its name, its size and its bytes.
pub struct Source {
    pub name: String,
    pub size: u64,
    pub bytes: Box<dyn Read + Send>,
}

/// The two ways into the guest. A transfer is started and abandoned over the session every service shares, which also
/// tells whether the image knows transfers; the bytes and the long commit go over a session of their own.
#[derive(Clone, Copy)]
pub struct Route<'a> {
    pub shared: &'a dyn Agent,
    pub own: &'a dyn Agent,
}

/// Who follows a transfer.
pub struct Watch<'a> {
    pub cancelled: &'a AtomicBool,
    /// The name of the file being sent and the percent of all bytes, at most twice a second.
    pub progress: &'a dyn Fn(&str, u8),
}

#[derive(Debug)]
pub enum TransferError {
    Cancelled,
    /// A file of the host could not be read whole.
    Read(String),
    Agent(AgentError),
}

impl From<AgentError> for TransferError {
    fn from(error: AgentError) -> TransferError {
        TransferError::Agent(error)
    }
}

/// How far a transfer is.
struct Sent<'a> {
    watch: &'a Watch<'a>,
    total: u64,
    done: u64,
    told: Option<Instant>,
}

impl<'a> Sent<'a> {
    fn start(watch: &'a Watch<'a>, total: u64) -> Sent<'a> {
        Sent {
            watch,
            total,
            done: 0,
            told: None,
        }
    }

    fn check(&self) -> Result<(), TransferError> {
        if self.watch.cancelled.load(Ordering::Acquire) {
            return Err(TransferError::Cancelled);
        }
        Ok(())
    }

    fn add(&mut self, name: &str, bytes: u64) {
        self.done += bytes;
        let ended = self.done >= self.total;
        let due = self.told.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY);
        if due || ended {
            self.told = Some(Instant::now());
            let percent = (self.done.saturating_mul(100))
                .checked_div(self.total)
                .unwrap_or(100);
            (self.watch.progress)(name, u8::try_from(percent.min(100)).unwrap_or(100));
        }
    }
}

/// The APKs of one app, installed; the agent's answer (`package`, `version_name`, `version_code`, `updated`).
pub fn install(
    route: Route<'_>,
    mut files: Vec<Source>,
    watch: &Watch<'_>,
) -> Result<Value, TransferError> {
    let total = files.iter().map(|file| file.size).sum();
    let name = files.first().map(|file| file.name.clone());
    let params = json!({"name": name.unwrap_or_default(), "size": total});
    let mut sent = Sent::start(watch, total);
    sent.check()?;
    let session = begin(route.shared, "package.install_begin", params)?;
    let result = (|| {
        for (index, file) in files.iter_mut().enumerate() {
            let mut params = Map::new();
            params.insert("session".into(), session.clone());
            params.insert("file".into(), json!(format!("{index}.apk")));
            params.insert("size".into(), json!(file.size));
            parts(route.own, "package.install_write", params, file, &mut sent)?;
        }
        sent.check()?;
        let params = json!({"session": session});
        Ok(route.own.call("package.install_commit", params, COMMIT)?)
    })();
    abandon(route.shared, "package.install_abort", &session, &result);
    result
}

/// One file into Download; the agent's answer (`name`).
pub fn put(route: Route<'_>, mut file: Source, watch: &Watch<'_>) -> Result<Value, TransferError> {
    let params = json!({"name": file.name, "size": file.size});
    let mut sent = Sent::start(watch, file.size);
    sent.check()?;
    let session = begin(route.shared, "file.put_begin", params)?;
    let result = (|| {
        let mut params = Map::new();
        params.insert("session".into(), session.clone());
        parts(route.own, "file.put_write", params, &mut file, &mut sent)?;
        sent.check()?;
        let params = json!({"session": session});
        Ok(route.own.call("file.put_commit", params, CALL)?)
    })();
    abandon(route.shared, "file.put_abort", &session, &result);
    result
}

fn begin(agent: &dyn Agent, method: &str, params: Value) -> Result<Value, TransferError> {
    let answer = agent.call(method, params, CALL)?;
    Ok(answer.get("session").cloned().unwrap_or(Value::Null))
}

fn abandon(
    agent: &dyn Agent,
    method: &str,
    session: &Value,
    result: &Result<Value, TransferError>,
) {
    if result.is_err() {
        // A guest that cannot be told drops the transfer by itself after a minute.
        let _ = agent.call(method, json!({"session": session}), ABORT);
    }
}

/// Every byte of `file`, part by part; `params` is what every part says beside its data.
fn parts(
    agent: &dyn Agent,
    method: &str,
    mut params: Map<String, Value>,
    file: &mut Source,
    sent: &mut Sent<'_>,
) -> Result<(), TransferError> {
    let mut left = file.size;
    let mut part = vec![0u8; PART];
    while left > 0 {
        sent.check()?;
        let length = usize::try_from(left).map_or(PART, |left| left.min(PART));
        file.bytes
            .read_exact(&mut part[..length])
            .map_err(|error| TransferError::Read(format!("{}: {error}", file.name)))?;
        params.insert("data".into(), json!(encode(&part[..length])));
        agent.call(method, Value::Object(params.clone()), CALL)?;
        left -= length as u64;
        sent.add(&file.name, length as u64);
    }
    Ok(())
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
