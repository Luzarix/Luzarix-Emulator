// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices.diagnose` (1.9, ADR 0045): one file with what an analysis of a device needs (`docs/diagnostics.md`).

pub use luz_control::protocol::types::trace::{TRACE_DURATION_MS, TraceCategory, TraceParams};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::DeviceSelector;

/// Params of `devices.diagnose`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnoseParams {
    pub device: DeviceSelector,
    /// Record what the running device does (LVMP `agent.trace`) and put it in; the call takes that much longer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<TraceParams>,
    /// Put the newest minidump of a crash in. It is memory of the crashed process and can hold whatever the device
    /// had in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub memory: bool,
}

/// Result of `devices.diagnose`: a zip on the computer of the service, and what is in it. The service sends it nowhere
/// and keeps the newest ten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnosis {
    /// Absolute path of the zip.
    pub path: String,
    pub size_bytes: u64,
    pub files: Vec<DiagnosisFile>,
    /// What there is but is not, or not whole, in the zip.
    pub left_out: Vec<DiagnosisGap>,
}

/// One file of the zip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosisFile {
    /// Its name in the zip (`logs/logcat.log`).
    pub name: String,
    /// Before it was packed.
    pub size_bytes: u64,
}

/// Something that is not in the zip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagnosisGap {
    pub name: String,
    /// Why, in English.
    pub reason: String,
}
