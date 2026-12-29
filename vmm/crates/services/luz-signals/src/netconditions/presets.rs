// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The presets: typical figures of each network kind.

use serde_json::{Map, Value, json};

/// The preset names (`auto` is taken as well).
pub const PRESET_NAMES: [&str; 9] = [
    "edge",
    "gsm",
    "hspa",
    "lte",
    "none",
    "nr",
    "offline",
    "umts",
    "wifi_poor",
];

/// The values of a preset (latency / jitter ms of added round trip, loss %, down / up kbit/s).
pub fn preset(name: &str) -> Option<Map<String, Value>> {
    let value = match name {
        "gsm" => {
            json!({"latency_ms": 520, "jitter_ms": 150, "loss_pct": 0.5, "down_kbps": 40, "up_kbps": 20})
        }
        "edge" => {
            json!({"latency_ms": 300, "jitter_ms": 90, "loss_pct": 0.3, "down_kbps": 220, "up_kbps": 110})
        }
        "umts" => {
            json!({"latency_ms": 140, "jitter_ms": 40, "loss_pct": 0.2, "down_kbps": 1800, "up_kbps": 384})
        }
        "hspa" => {
            json!({"latency_ms": 80, "jitter_ms": 25, "loss_pct": 0.1, "down_kbps": 9000, "up_kbps": 2500})
        }
        "lte" => {
            json!({"latency_ms": 38, "jitter_ms": 12, "loss_pct": 0.05, "down_kbps": 35000, "up_kbps": 12000})
        }
        "nr" => {
            json!({"latency_ms": 18, "jitter_ms": 6, "loss_pct": 0.02, "down_kbps": 180000, "up_kbps": 45000})
        }
        "wifi_poor" => {
            json!({"latency_ms": 60, "jitter_ms": 40, "loss_pct": 2.0, "down_kbps": 2000, "up_kbps": 1000})
        }
        "offline" => json!({"offline": true}),
        "none" => json!({}),
        _ => return None,
    };
    value.as_object().cloned()
}

/// The preset `auto` uses for a radio generation.
pub(super) fn rat_preset(rat: &str) -> Option<&'static str> {
    match rat {
        "gsm" => Some("edge"),
        "umts" => Some("hspa"),
        "lte" => Some("lte"),
        "nr" => Some("nr"),
        _ => None,
    }
}
