// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `probe`: functional checks of the host for the readiness check.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params of `probe`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeParams {
    /// Check names to run; empty runs all of them.
    #[serde(default)]
    pub checks: Vec<String>,
}

/// Outcome of one check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeResult {
    /// Check name (`hypervisor.partition`, `hypervisor.vcpu`, `memory.map`, ...).
    pub name: String,
    pub ok: bool,
    /// What was measured or why it failed.
    pub detail: String,
    pub duration_ms: u32,
}

/// Result of `probe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeReport {
    pub results: Vec<ProbeResult>,
}
