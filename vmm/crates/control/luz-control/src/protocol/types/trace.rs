// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `agent.trace` (1.12, ADR 0045): what Android and the host did during some seconds, recorded with Android's own
//! `perfetto`. The result names files of the computer that runs the device, so the method is for local clients only.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The shortest and the longest recording.
pub const TRACE_DURATION_MS: std::ops::RangeInclusive<u32> = 1_000..=60_000;

/// Params of `agent.trace`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceParams {
    #[schemars(range(min = 1_000, max = 60_000))]
    pub duration_ms: u32,
    /// What is recorded; empty or absent: all of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 5))]
    pub categories: Vec<TraceCategory>,
}

/// A part of what Android does. The device knows what to record for each; a client cannot ask for anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TraceCategory {
    /// Frames: the apps' drawing, SurfaceFlinger, which frame came late and why.
    Graphics,
    /// Touches and keys on their way to the app.
    Input,
    /// Which thread runs when and what wakes it.
    Scheduling,
    /// Memory of the processes and of the system.
    Memory,
    /// Calls between processes.
    Binder,
}

/// Result of `agent.trace`: absolute paths of files in the device's folder; those of the newest three traces are kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceResult {
    /// The recording, for `ui.perfetto.dev` or any other reader of perfetto's traces.
    pub trace: String,
    pub size_bytes: u64,
    /// JSON lines with the host's side of the same time, laid over the trace by the guest's boot time
    /// (`docs/diagnostics.md`).
    pub host: String,
}
