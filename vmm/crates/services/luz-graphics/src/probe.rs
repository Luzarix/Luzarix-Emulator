// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The functional check of the GPU path (ADR 0018): gfxstream started in a child process, the result kept per
//! (GPU, driver, gfxstream build). A crash, a 20 s timeout or an error code fails it; gfxstream's error lines are
//! the reason. A failed device start is kept the same way.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cache;
use crate::child::TIMEOUT;
use crate::gpu::Gpu;
use crate::host::{ChildEnd, Host};

const ERROR_LIMIT: usize = 512;

/// `GpuProbe` of lea/1.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Probe {
    pub ok: bool,
    pub ms: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub cached: bool,
}

fn limited(text: &str) -> String {
    text.chars().take(ERROR_LIMIT).collect()
}

/// What a run of the check says: whether it passed, whether it got to gfxstream, why it failed.
fn verdict(end: ChildEnd) -> (bool, bool, Option<String>) {
    match end {
        ChildEnd::Ended {
            code,
            stdout,
            stderr,
        } => {
            let output: Vec<&str> = stdout.split_whitespace().collect();
            let ok = code == 0 && output.last() == Some(&"ok");
            let reached = output.first() == Some(&"start");
            let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
            let tail = lines[lines.len().saturating_sub(3)..].join("; ");
            let error = if ok {
                None
            } else if tail.is_empty() {
                Some(format!("gfxstream ended with code {code}"))
            } else {
                Some(tail)
            };
            (ok, reached, error)
        }
        ChildEnd::TimedOut => {
            let seconds = TIMEOUT.as_secs();
            let error = format!("gfxstream did not start in {seconds} s");
            (false, true, Some(error))
        }
        ChildEnd::NotStarted(error) => (
            false,
            false,
            Some(format!("the check did not start: {error}")),
        ),
    }
}

/// gfxstream on `gpu`: the kept result unless `refresh`, else a run.
pub fn run(host: &dyn Host, backend: &Path, gpu: &Gpu, folder: &Path, refresh: bool) -> Probe {
    // A backend that cannot be looked at keeps nothing; the run then says why it fails.
    let key = cache::key(gpu, backend).ok();
    if !refresh
        && let Some(entry) = key.as_deref().and_then(|key| cache::kept(folder, key))
        && let Ok(mut probe) = serde_json::from_value::<Probe>(entry)
    {
        probe.cached = true;
        return probe;
    }
    let started = host.now_ms();
    let (ok, reached, error) = verdict(host.run_check(backend, gpu.index));
    let now = host.now_ms();
    let probe = Probe {
        ok,
        ms: u32::try_from(now - started).unwrap_or(0),
        error: error.map(|text| limited(&text)),
        cached: false,
    };
    // The check itself failing says nothing about the GPU.
    if reached && let Some(key) = key {
        cache::keep(folder, &key, entry(&probe, now));
    }
    probe
}

fn entry(probe: &Probe, at_ms: i64) -> Value {
    let mut entry = json!({"ok": probe.ok, "ms": probe.ms, "at_ms": at_ms});
    if let Some(error) = &probe.error {
        entry["error"] = json!(error);
    }
    entry
}

/// A device on this GPU ended before Android booted: `auto` uses the processor until the driver or the runtime
/// changes.
pub fn record_failure(host: &dyn Host, backend: &Path, gpu: &Gpu, folder: &Path, reason: &str) {
    if let Ok(key) = cache::key(gpu, backend) {
        let probe = Probe {
            error: Some(limited(&format!("a device start failed: {reason}"))),
            ..Probe::default()
        };
        cache::keep(folder, &key, entry(&probe, host.now_ms()));
    }
}

/// A device on this GPU lost it (ADR 0021); returns the incidents of the last 30 minutes.
pub fn record_loss(host: &dyn Host, backend: &Path, gpu: &Gpu, folder: &Path) -> usize {
    cache::key(gpu, backend).map_or(0, |key| cache::record_loss(folder, &key, host.now_ms()))
}

/// Incidents of this GPU in the last 30 minutes.
pub fn recent_losses(host: &dyn Host, backend: &Path, gpu: &Gpu, folder: &Path) -> usize {
    cache::key(gpu, backend).map_or(0, |key| {
        cache::recent_losses(folder, &key, host.now_ms()).len()
    })
}
