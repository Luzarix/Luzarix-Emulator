// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `biometric.*` (1.12, ADR 0037): the device's fingerprint reader.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Params of `biometric.touch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BiometricTouchParams {
    /// Which of the user's ten fingers.
    #[schemars(range(min = 1, max = 10))]
    pub finger: u8,
}

/// Result of `biometric.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BiometricStatus {
    /// The fingers that were added in Android's settings, lowest first.
    pub enrolled: Vec<u8>,
}
