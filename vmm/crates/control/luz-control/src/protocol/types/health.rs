// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `vm.health` (1.6, ADR 0014): what went wrong inside Android on the running device — not responding apps,
//! crashes, restarts of the framework or of init services, too little free memory.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What kind of trouble a health issue is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HealthKind {
    /// An app or a system process did not respond ("isn't responding", `am_anr`).
    Anr,
    /// A Java process crashed (`am_crash`).
    Crash,
    /// A native process crashed (a tombstone).
    NativeCrash,
    /// The framework (`system_server`) started again without a reboot.
    SystemRestart,
    /// An init service exited with an error again and again.
    ServiceRestarts,
    /// The guest's available memory stayed below the threshold (about 300 MB).
    LowMemory,
    /// The device answers nothing: neither the agent nor ADB (LVMP 1.12, ADR 0046).
    NotResponding,
}

/// One kind of trouble of one process, counted over the running instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HealthIssue {
    pub kind: HealthKind,
    /// The package, process or init service; `system` for `system_restart` and `low_memory`.
    pub process: String,
    /// What Android said the last time (the ANR reason, the exception, the exit status), at most 512 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// How many times it happened since the device started.
    pub count: u32,
    /// Unix time in milliseconds of the first and the last time.
    pub first_ms: u64,
    pub last_ms: u64,
}

/// The guest's memory as Android sees it (`/proc/meminfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GuestMemory {
    pub total_mib: u32,
    pub available_mib: u32,
}

/// Result of `vm.health`: every issue of the running instance, the most recent first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HealthReport {
    pub issues: Vec<HealthIssue>,
    /// The last sample; absent before `luzarix-agent` answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<GuestMemory>,
}
