// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the gamepad's state and events.

use super::*;
use crate::input::tests::Capture;

fn gamepad() -> (Gamepad, Capture) {
    let capture = Capture::default();
    let device = InputDevice::with_sink(Box::new(capture.clone()));
    (Gamepad::new(device), capture)
}

fn axes(values: &[(&str, f32)]) -> BTreeMap<String, f32> {
    let named = values.iter().map(|(name, value)| ((*name).into(), *value));
    named.collect()
}

#[test]
fn only_what_changed_goes_to_the_guest() {
    let (gamepad, capture) = gamepad();
    let now = Instant::now();
    let a = ["BTN_A".to_string()];
    gamepad.set(&a, &axes(&[("ABS_X", -1.0)]), now).unwrap();
    gamepad.set(&a, &axes(&[("ABS_X", -1.0)]), now).unwrap();
    gamepad.set(&a, &axes(&[("ABS_X", 0.5)]), now).unwrap();
    gamepad.set(&[], &axes(&[("ABS_GAS", 1.0)]), now).unwrap();
    let sync = (EV_SYN, 0, 0);
    let expected = [
        (EV_KEY, 304, 1),
        (EV_ABS, 0, -32768),
        sync,
        (EV_ABS, 0, 16384),
        sync,
        (EV_KEY, 304, 0),
        (EV_ABS, 0, 0),
        (EV_ABS, 9, 1023),
        sync,
    ];
    assert_eq!(capture.events(), expected);
}

#[test]
fn a_state_that_is_not_repeated_runs_out() {
    let (gamepad, capture) = gamepad();
    let start = Instant::now();
    let held = ["BTN_START".to_string()];
    gamepad.set(&held, &axes(&[]), start).unwrap();
    let repeated = start + Duration::from_secs(2);
    gamepad.set(&held, &axes(&[]), repeated).unwrap();
    gamepad.release_old(start + HELD_FOR);
    assert_eq!(capture.events().len(), 2, "still held");
    gamepad.release_old(repeated + HELD_FOR);
    gamepad.release_old(repeated + HELD_FOR * 2);
    assert_eq!(capture.events()[2..], [(EV_KEY, 315, 0), (EV_SYN, 0, 0)]);
}

#[test]
fn what_it_does_not_have_changes_nothing() {
    let (gamepad, capture) = gamepad();
    let refusal = |buttons: &[&str], values: &[(&str, f32)]| {
        let buttons: Vec<_> = buttons.iter().map(|name| (*name).to_string()).collect();
        let refused = gamepad.set(&buttons, &axes(values), Instant::now());
        refused.unwrap_err().to_string()
    };
    assert!(refusal(&["BTN_A", "BTN_NORTH"], &[]).contains("no button BTN_NORTH; it has BTN_A,"));
    assert!(refusal(&[], &[("ABS_RX", 0.0)]).contains("no axis ABS_RX"));
    let range = refusal(&["BTN_A"], &[("ABS_BRAKE", -0.5)]);
    assert_eq!(range, "ABS_BRAKE takes 0 to 1, not -0.5");
    assert!(refusal(&[], &[("ABS_X", f32::NAN)]).contains("-1 to 1"));
    assert_eq!(capture.events(), []);
}

#[test]
fn crosvm_is_told_every_button_and_axis() {
    let told = Gamepad::description();
    assert_eq!(told["events"][0]["supported_events"]["BTN_Y"], 308);
    assert_eq!(told["events"][1]["supported_events"]["ABS_RZ"], 5);
    let limits = told["axis_info"].as_array().unwrap();
    assert_eq!(limits.len(), AXES.len());
    assert_eq!(limits[0]["min"], 4_294_934_528_u32);
    assert_eq!(limits[6]["min"], u32::MAX);
}
