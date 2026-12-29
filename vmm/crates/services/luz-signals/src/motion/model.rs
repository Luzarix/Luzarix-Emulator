// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The names of the motion models and what `sensor.model.status` reports.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A motion model of the board's sensors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    /// Follows the GNSS fix: still → `hand`, 0.4-3 m/s → `walk`, faster → `drive`.
    #[default]
    Auto,
    /// Flat, screen up; sensor noise only.
    Table,
    /// Held for reading, slow drift of the hand, tremor.
    Hand,
    /// The hand pose plus the step cycle.
    Walk,
    /// In a car holder: road vibration, acceleration, turns.
    Drive,
}

/// Every model name, as the LVMP methods take them.
pub const MODELS: [&str; 5] = ["auto", "table", "hand", "walk", "drive"];

impl Model {
    pub fn as_str(self) -> &'static str {
        match self {
            Model::Auto => "auto",
            Model::Table => "table",
            Model::Hand => "hand",
            Model::Walk => "walk",
            Model::Drive => "drive",
        }
    }

    /// The phone is in the hand (a call raises it to the ear).
    pub fn in_hand(self) -> bool {
        matches!(self, Model::Hand | Model::Walk)
    }
}

impl fmt::Display for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Model {
    type Err = String;

    fn from_str(text: &str) -> Result<Model, String> {
        match text {
            "auto" => Ok(Model::Auto),
            "table" => Ok(Model::Table),
            "hand" => Ok(Model::Hand),
            "walk" => Ok(Model::Walk),
            "drive" => Ok(Model::Drive),
            _ => Err(format!("model must be one of {MODELS:?}")),
        }
    }
}

/// The body as `sensor.model.status` shows it (the service adds `pinned` and `rate_hz`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionStatus {
    pub model: Model,
    pub active: Model,
    pub heading_deg: f64,
    pub gravity: [f64; 3],
    pub steps: u64,
    pub at_ear: bool,
}
