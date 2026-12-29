// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Why a device ended although nobody stopped it, for people.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::runtime::EXIT_FILE;

/// How a runtime that was followed to its end said goodbye.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Goodbye {
    /// It said that the device stopped.
    Said,
    /// Its connection just ended.
    Silent,
}

/// Why a device nobody stopped ended, for people. One that never booted always has a reason; one that had booted has
/// none when Android itself ended it. `known`: what the runtime put down as the reason; `written`: its last errors.
pub(super) fn why_it_ended(
    outcome: Result<Goodbye, String>,
    booted: bool,
    has_cause: bool,
    known: Option<String>,
    written: Option<String>,
) -> Option<String> {
    match outcome {
        Err(message) => Some(known.or(written).unwrap_or(message)),
        Ok(_) if known.is_some() => known,
        Ok(_) if has_cause => written,
        Ok(Goodbye::Said) if booted => None,
        Ok(Goodbye::Silent) if booted => {
            Some("the program that runs the device (luzvm) ended unexpectedly".into())
        }
        Ok(_) => Some(written.unwrap_or_else(|| {
            "the device ended before Android had started; its folder has the logs (crosvm.log, serial.log)".into()
        })),
    }
}

/// Whether the runtime itself crashed or was killed under a booted device (ADR 0046): it writes how a run ended and says
/// goodbye, and neither happened. The virtual machine ends with it.
pub(super) fn runtime_crashed(
    outcome: &Result<Goodbye, String>,
    booted: bool,
    device_dir: &Path,
) -> bool {
    booted && matches!(outcome, Ok(Goodbye::Silent)) && !device_dir.join(EXIT_FILE).exists()
}

/// The reason in `exit.json` of an end nobody asked for and that has no cause of its own (ADR 0021).
pub(super) fn unasked_end(device_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(device_dir.join(EXIT_FILE)).ok()?;
    let end: Value = serde_json::from_str(&text).ok()?;
    let detail = end["detail"].as_str().filter(|text| !text.is_empty())?;
    matches!(end["reason"].as_str(), Some("vm_ended" | "vm_failed")).then(|| detail.to_string())
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
