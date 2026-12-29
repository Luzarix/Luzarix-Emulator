// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the battery reports: the line crosvm's goldfish battery reads and `battery.status`.

use serde::{Deserialize, Serialize};

use super::BatteryState;

pub const HEALTH_GOOD: i64 = 1;
pub const HEALTH_OVERHEAT: i64 = 2;
pub const RESISTANCE_OHM: f64 = 0.12;
/// The charger as the guest sees it: a 9 V / 2 A adapter.
pub const CHARGER_UV: i64 = 9_000_000;
pub const CHARGER_UA: i64 = 2_000_000;
/// Open-circuit voltage of a Li-ion cell (level %, volts).
const OCV: [(f64, f64); 9] = [
    (0.0, 3.40),
    (5.0, 3.62),
    (10.0, 3.68),
    (20.0, 3.73),
    (40.0, 3.79),
    (60.0, 3.87),
    (80.0, 4.00),
    (90.0, 4.08),
    (100.0, 4.33),
];

/// The open-circuit voltage at `level` %.
pub fn open_circuit_volts(level: f64) -> f64 {
    for pair in OCV.windows(2) {
        let ((l0, v0), (l1, v1)) = (pair[0], pair[1]);
        if level <= l1 {
            return v0 + (v1 - v0) * (level.max(l0) - l0) / (l1 - l0);
        }
    }
    OCV[OCV.len() - 1].1
}

/// What `battery.status` and `battery.set` return.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatteryStatus {
    pub level: i64,
    pub status: String,
    pub plugged: String,
    pub usage: String,
    pub auto: bool,
    pub temperature_c: f64,
    pub voltage_mv: i64,
    pub current_ma: i64,
    pub full_mah: i64,
    pub design_mah: i64,
    pub cycle_count: i64,
}

impl BatteryState {
    /// Terminal voltage, volts.
    pub fn volts(&self) -> f64 {
        open_circuit_volts(self.level) + self.current_ma / 1000.0 * RESISTANCE_OHM
    }

    /// The state as crosvm's goldfish battery reads it: `key=value` pairs and a line feed.
    pub fn line(&mut self) -> String {
        let plugged = self.plugged != "none";
        let status = match self.status() {
            "charging" => 1,
            "full" => 4,
            _ => 2,
        };
        let current_avg = (self.current_ma * 1000.0 * self.rng.uniform(0.96, 1.04)) as i64;
        let values: [(&str, i64); 14] = [
            ("ac", i64::from(plugged)),
            ("status", status),
            (
                "health",
                if self.temperature >= 47.0 {
                    HEALTH_OVERHEAT
                } else {
                    HEALTH_GOOD
                },
            ),
            ("present", 1),
            ("capacity", self.level.round_ties_even() as i64),
            ("voltage", (self.volts() * 1_000_000.0) as i64),
            ("temp", (self.temperature * 10.0).round_ties_even() as i64),
            ("current", (self.current_ma * 1000.0) as i64),
            ("current_avg", current_avg),
            (
                "charge_counter",
                (self.full_mah as f64 * 1000.0 * self.level / 100.0) as i64,
            ),
            ("charge_full", self.full_mah * 1000),
            ("voltage_max", if plugged { CHARGER_UV } else { 0 }),
            ("current_max", if plugged { CHARGER_UA } else { 0 }),
            ("cycle_count", self.cycle_count),
        ];
        let pairs: Vec<String> = values
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        pairs.join(" ") + "\n"
    }

    /// What `battery.status` reports.
    pub fn describe(&self) -> BatteryStatus {
        BatteryStatus {
            level: self.level.round_ties_even() as i64,
            status: self.status().into(),
            plugged: self.plugged.clone(),
            usage: self.usage.clone(),
            auto: self.auto,
            temperature_c: (self.temperature * 10.0).round_ties_even() / 10.0,
            voltage_mv: (self.volts() * 1000.0) as i64,
            current_ma: self.current_ma as i64,
            full_mah: self.full_mah,
            design_mah: self.design_mah,
            cycle_count: self.cycle_count,
        }
    }
}
