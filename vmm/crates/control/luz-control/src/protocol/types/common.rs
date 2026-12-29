// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Types shared by several method groups.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// No members: the result of methods that only report success.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Empty {}

/// Guest architecture of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Arch {
    /// x86_64 board on Windows Hypervisor Platform.
    X86_64,
    /// arm64 board on Hypervisor.framework.
    Arm64,
}

/// Selects one display of the board; 0 is the main display.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DisplaySelector {
    /// Display index, 0 by default.
    #[serde(default)]
    #[schemars(range(max = 3))]
    pub index: u8,
}
