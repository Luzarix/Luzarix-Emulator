// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use crate::battery::{BatteryState, open_circuit_volts};

fn parse(line: &str) -> BTreeMap<String, i64> {
    line.split_whitespace()
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (key.to_string(), value.parse().unwrap())
        })
        .collect()
}

fn state() -> BatteryState {
    let mut state = BatteryState::with_cell(4500, 4300, 100, 50.0);
    state.auto = false;
    state
}

#[test]
fn open_circuit_curve_rises_with_the_level() {
    let volts: Vec<f64> = (0..=100)
        .step_by(5)
        .map(|l| open_circuit_volts(l as f64))
        .collect();
    assert!(volts.windows(2).all(|w| w[0] <= w[1]));
    assert!(3.3 < volts[0] && volts[0] < 3.5 && 4.2 < volts[20] && volts[20] < 4.4);
}

#[test]
fn discharge_follows_usage() {
    let (mut active, mut idle) = (state(), state());
    active.usage = "active".into();
    idle.usage = "idle".into();
    active.advance(3600.0, 0.0);
    idle.advance(3600.0, 0.0);
    assert!(
        40.0 < active.level && active.level < 47.0,
        "{}",
        active.level
    );
    assert!(49.0 < idle.level && idle.level < 50.0, "{}", idle.level);
    assert!(active.current_ma < 0.0 && active.status() == "discharging");
}

#[test]
fn charge_tapers_and_ends_full() {
    let mut s = state();
    s.plugged = "ac".into();
    s.advance(600.0, 0.0);
    let quick = s.current_ma;
    s.level = 95.0;
    s.advance(60.0, 0.0);
    assert!(quick > 1500.0 && s.current_ma < 600.0 && s.status() == "charging");
    for _ in 0..200 {
        s.advance(60.0, 0.0);
    }
    assert!(s.level == 100.0 && s.status() == "full");
}

#[test]
fn user_plugs_in_low_and_takes_it_off_full() {
    let mut s = state();
    (s.auto, s.level, s.plug_at, s.unplug_after, s.usage) =
        (true, 20.3, 20.0, 60.0, "heavy".into());
    s.advance(120.0, 1000.0);
    assert_eq!(s.plugged, "ac");
    s.level = 100.0;
    s.full_since = 1000.0;
    s.advance(30.0, 1100.0);
    assert!(s.plugged == "none" && (15.0..=25.0).contains(&s.plug_at));
}

#[test]
fn line_carries_the_guest_values() {
    let mut s = state();
    (s.plugged, s.level, s.temperature) = ("ac".into(), 80.0, 31.25);
    s.advance(0.0, 0.0);
    let values = parse(&s.line());
    assert!(values["ac"] == 1 && values["status"] == 1 && values["capacity"] == 80);
    assert!((values["temp"] - 312).abs() <= 3 && values["charge_full"] == 4_300_000);
    assert!(values["voltage_max"] == 9_000_000 && values["current"] > 0);
    let unplugged = parse(&state().line());
    assert!(unplugged["ac"] == 0 && unplugged["status"] == 2 && unplugged["voltage_max"] == 0);
    let line = s.line();
    assert!(line.starts_with("ac=1 status=1 health=1 present=1 capacity=80 "));
    assert!(line.split_whitespace().count() == 14 && line.ends_with('\n'));
}

#[test]
fn resume_after_the_device_was_off() {
    let mut charging = state();
    (charging.plugged, charging.level, charging.updated_at) = ("ac".into(), 40.0, 0.0);
    charging.resume(86400.0);
    assert_eq!(charging.level, 100.0);
    let mut idle = state();
    (idle.level, idle.updated_at) = (40.0, 0.0);
    idle.resume(86400.0 * 2.0);
    assert!(39.0 < idle.level && idle.level < 40.0);
}

#[test]
fn auto_usage_follows_the_screen() {
    let mut s = state();
    (s.usage, s.screen_on) = ("auto".into(), false);
    s.advance(60.0, 0.0);
    let asleep = s.current_ma;
    s.screen_on = true;
    s.advance(60.0, 0.0);
    assert!(-60.0 < asleep && asleep < 0.0 && s.current_ma < -150.0);
}

#[test]
fn the_file_shape_round_trips_with_defaults() {
    let s = BatteryState::random();
    assert!((55.0..=95.0).contains(&s.level) && s.plugged == "none");
    let value = serde_json::to_value(&s).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 14);
    let old: BatteryState = serde_json::from_str(
        r#"{"design_mah": 4000, "full_mah": 3900, "cycle_count": 5, "level": 50}"#,
    )
    .unwrap();
    assert!(old.auto && old.usage == "auto" && old.plug_at == 20.0);
}
