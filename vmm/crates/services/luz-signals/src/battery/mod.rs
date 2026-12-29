// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Battery charge model (stage A5), kept per device in `battery.json` so the level goes on from where it was.
//!
//! A cell of its own (design capacity, wear, cycle count); discharge by usage (`idle`, `active`, `heavy`;
//! `auto` follows the screen) with noise; charge at constant current up to 80 %, then tapering, `full` at
//! 100 %; voltage from the Li-ion open-circuit curve and the internal resistance; temperature from the
//! ambient, the load and charging; in `auto` the user plugs in at 15-25 % and unplugs a while after full.
//! The crosvm goldfish battery reads [`BatteryState::line`].

use serde::{Deserialize, Serialize};

use crate::random::Rng;

mod report;

pub use report::{
    BatteryStatus, CHARGER_UA, CHARGER_UV, HEALTH_GOOD, HEALTH_OVERHEAT, RESISTANCE_OHM,
    open_circuit_volts,
};

/// Seconds between model steps of the service.
pub const TICK_SECONDS: f64 = 20.0;
/// Constant-current phase of an AC charger, mA.
pub const CHARGE_MA: f64 = 1800.0;
pub const TAPER_FROM: f64 = 80.0;
pub const TAPER_END_MA: f64 = 180.0;
/// The `plugged` values.
pub const PLUGS: [&str; 2] = ["none", "ac"];
/// The `usage` values.
pub const USAGES: [&str; 4] = ["idle", "active", "heavy", "auto"];

/// Mean current drawn (mA) and its spread per usage.
fn usage_ma(usage: &str) -> (f64, f64) {
    match usage {
        "idle" => (28.0, 8.0),
        "heavy" => (780.0, 150.0),
        _ => (330.0, 70.0),
    }
}

fn yes() -> bool {
    true
}
fn plug_none() -> String {
    "none".into()
}
fn usage_auto() -> String {
    "auto".into()
}
fn room() -> f64 {
    27.0
}
fn plug_level() -> f64 {
    20.0
}
fn unplug_seconds() -> f64 {
    1800.0
}
fn now_epoch() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// The battery of one device; serde shape = `battery.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryState {
    pub design_mah: i64,
    pub full_mah: i64,
    pub cycle_count: i64,
    pub level: f64,
    #[serde(default = "plug_none")]
    pub plugged: String,
    #[serde(default = "usage_auto")]
    pub usage: String,
    /// What `auto` usage follows.
    #[serde(default = "yes")]
    pub screen_on: bool,
    #[serde(default = "yes")]
    pub auto: bool,
    /// °C.
    #[serde(default = "room")]
    pub temperature: f64,
    /// Positive while charging.
    #[serde(default)]
    pub current_ma: f64,
    /// When charging reached 100 % (epoch seconds).
    #[serde(default)]
    pub full_since: f64,
    /// The level the user plugs in at (auto).
    #[serde(default = "plug_level")]
    pub plug_at: f64,
    /// Seconds full before the user takes the phone off (auto).
    #[serde(default = "unplug_seconds")]
    pub unplug_after: f64,
    #[serde(default = "now_epoch")]
    pub updated_at: f64,
    #[serde(skip, default = "Rng::from_os")]
    rng: Rng,
}

impl BatteryState {
    /// A state with the given cell, `plugged` none, `usage` and `auto` on (the defaults of the file).
    pub fn with_cell(design_mah: i64, full_mah: i64, cycle_count: i64, level: f64) -> BatteryState {
        BatteryState {
            design_mah,
            full_mah,
            cycle_count,
            level,
            plugged: plug_none(),
            usage: usage_auto(),
            screen_on: true,
            auto: true,
            temperature: room(),
            current_ma: 0.0,
            full_since: 0.0,
            plug_at: plug_level(),
            unplug_after: unplug_seconds(),
            updated_at: now_epoch(),
            rng: Rng::from_os(),
        }
    }

    /// A random cell of a phone in use.
    pub fn random() -> BatteryState {
        let mut rng = Rng::from_os();
        let design = *rng.choose(&[4000, 4300, 4500, 4700, 5000]).unwrap_or(&4500);
        let full = (design as f64 * rng.uniform(0.90, 0.99)) as i64;
        let mut state =
            BatteryState::with_cell(design, full, rng.range(40, 420), rng.uniform(55.0, 95.0));
        state.plug_at = rng.uniform(15.0, 25.0);
        state.unplug_after = rng.uniform(600.0, 3600.0);
        state
    }

    /// `charging`, `discharging` or `full`.
    pub fn status(&self) -> &'static str {
        if self.plugged == "none" {
            "discharging"
        } else if self.level >= 100.0 {
            "full"
        } else {
            "charging"
        }
    }

    /// Runs the model forward by `seconds`; `now` is the epoch time.
    pub fn advance(&mut self, seconds: f64, now: f64) {
        self.current_ma = if self.plugged == "none" {
            let usage = match (self.usage.as_str(), self.screen_on) {
                ("auto", true) => "active",
                ("auto", false) => "idle",
                (other, _) => other,
            };
            let (mean, spread) = usage_ma(usage);
            -(self.rng.gauss(mean, spread / 2.0).max(5.0))
        } else if self.level >= 100.0 {
            self.rng.uniform(0.0, 25.0)
        } else {
            let taper = if self.level < TAPER_FROM {
                1.0
            } else {
                ((100.0 - self.level) / (100.0 - TAPER_FROM)).max(0.0)
            };
            (CHARGE_MA * taper).max(TAPER_END_MA) * self.rng.uniform(0.95, 1.03)
        };
        let level = self.level + self.current_ma * seconds / 3600.0 / self.full_mah as f64 * 100.0;
        if self.level < 100.0 && 100.0 <= level {
            if self.rng.unit() < 0.6 {
                self.cycle_count += 1;
            }
            self.full_since = now;
        }
        self.level = level.clamp(0.0, 100.0);
        let load = self.current_ma.abs() / 1000.0;
        let charging = if self.status() == "charging" {
            6.0
        } else {
            0.0
        };
        let target = 25.0 + charging + 7.0 * load;
        self.temperature += (target - self.temperature) * (seconds / 600.0).min(1.0)
            + self.rng.uniform(-0.15, 0.15);
        if self.auto {
            self.user(now);
        }
        self.updated_at = now;
    }

    fn user(&mut self, now: f64) {
        if self.plugged == "none" && self.level <= self.plug_at {
            self.plugged = "ac".into();
        } else if self.plugged != "none"
            && self.level >= 100.0
            && now - self.full_since >= self.unplug_after
        {
            self.plugged = "none".into();
            self.plug_at = self.rng.uniform(15.0, 25.0);
            self.unplug_after = self.rng.uniform(600.0, 3600.0);
        }
    }

    /// While the device was off: a charger fills it, otherwise a little self-discharge.
    pub fn resume(&mut self, now: f64) {
        let days = (now - self.updated_at).max(0.0) / 86400.0;
        if self.plugged != "none" {
            self.level = 100.0;
            self.full_since = now;
        } else {
            self.level = (self.level - 0.4 * days).max(1.0);
        }
        self.temperature = 25.0 + self.rng.uniform(-1.0, 2.0);
        self.updated_at = now;
    }
}

/// The epoch time now, seconds.
pub fn now() -> f64 {
    now_epoch()
}
