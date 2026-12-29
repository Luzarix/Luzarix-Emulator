// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `session.*`: the handshake that opens every connection.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::Arch;

/// Params of `session.hello`, the first request on every connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HelloParams {
    /// Client name and version, for logs (`luzarix-engine/2026.11`, `luzctl/0.1.0`).
    #[schemars(length(min = 1, max = 128))]
    pub client: String,
    /// LVMP versions the client speaks, preferred first (`1.0`).
    #[schemars(length(min = 1), inner(regex(pattern = r"^[0-9]+\.[0-9]+$")))]
    pub versions: Vec<String>,
    /// Event names to receive on this connection; empty means none.
    #[serde(default)]
    pub events: Vec<String>,
}

/// Result of `session.hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HelloResult {
    /// LVMP version chosen for this connection.
    pub version: String,
    /// Server name and version (`luzvm/0.1.0`).
    pub server: String,
    /// Board description name (`docs/board.md`).
    pub board: String,
    /// Guest architecture.
    pub arch: Arch,
    /// Methods this server implements; a call outside the list fails with `method not found`.
    pub methods: Vec<String>,
    /// Events this server can send.
    pub events: Vec<String>,
}
