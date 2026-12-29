// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The power modes of a device (`luz-config` `power_mode`, LVMP `vm.power_mode.set`).

use std::fmt;

use serde::Serialize;

/// Power modes, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerMode {
    Eco,
    Balanced,
    Performance,
}

/// A mode name that is none of `eco`, `balanced`, `performance`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownMode(pub String);

impl fmt::Display for UnknownMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Quoted as Python's `repr`: the text of LVMP's `invalid_params`.
        write!(f, "unknown power mode '{}'", self.0)
    }
}

impl std::error::Error for UnknownMode {}

impl PowerMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Eco => "eco",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    pub fn from_name(name: &str) -> Result<PowerMode, UnknownMode> {
        match name {
            "eco" => Ok(Self::Eco),
            "balanced" => Ok(Self::Balanced),
            "performance" => Ok(Self::Performance),
            other => Err(UnknownMode(other.to_string())),
        }
    }

    /// What the display's rate is divided by.
    pub(crate) fn divisor(self) -> u32 {
        match self {
            Self::Performance => 1,
            Self::Balanced => 2,
            Self::Eco => 3,
        }
    }
}
