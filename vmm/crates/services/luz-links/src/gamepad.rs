// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The board's gamepad (ADR 0042): what crosvm is told about it, and its state as events.
//!
//! A client sends the whole state each time; the guest gets what changed. A state that holds something runs out unless
//! it is repeated, so a client that is gone leaves no button pressed.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::input::{EV_ABS, EV_KEY, EV_SYN, Event, InputDevice};

/// How long a state that holds something lasts without being repeated.
pub const HELD_FOR: Duration = Duration::from_secs(3);

/// Android's `Generic.kl` makes `BUTTON_A` … of these codes. The letters are those of the common layout: A at the
/// bottom, B right, X left, Y at the top. Linux calls X and Y `BTN_NORTH` and `BTN_WEST` too, which is the wrong way
/// round for that layout, so those names are not taken.
pub const BUTTONS: [(&str, u16); 11] = [
    ("BTN_A", 304),
    ("BTN_B", 305),
    ("BTN_X", 307),
    ("BTN_Y", 308),
    ("BTN_TL", 310),
    ("BTN_TR", 311),
    ("BTN_SELECT", 314),
    ("BTN_START", 315),
    ("BTN_MODE", 316),
    ("BTN_THUMBL", 317),
    ("BTN_THUMBR", 318),
];

/// An axis: its name, code and what the guest is told about its values.
struct Axis {
    name: &'static str,
    code: u16,
    min: i32,
    max: i32,
    fuzz: u32,
    flat: u32,
}

const fn stick(name: &'static str, code: u16) -> Axis {
    Axis {
        name,
        code,
        min: -32768,
        max: 32767,
        fuzz: 16,
        flat: 128,
    }
}

const fn trigger(name: &'static str, code: u16) -> Axis {
    Axis {
        name,
        code,
        min: 0,
        max: 1023,
        fuzz: 0,
        flat: 0,
    }
}

const fn pad(name: &'static str, code: u16) -> Axis {
    Axis {
        name,
        code,
        min: -1,
        max: 1,
        fuzz: 0,
        flat: 0,
    }
}

/// The limits of the common gamepads under Linux.
const AXES: [Axis; 8] = [
    stick("ABS_X", 0x00),
    stick("ABS_Y", 0x01),
    stick("ABS_Z", 0x02),
    stick("ABS_RZ", 0x05),
    trigger("ABS_GAS", 0x09),
    trigger("ABS_BRAKE", 0x0A),
    pad("ABS_HAT0X", 0x10),
    pad("ABS_HAT0Y", 0x11),
];

impl Axis {
    /// `value` (-1 to 1, a trigger 0 to 1) in the guest's units.
    fn units(&self, value: f32) -> i32 {
        let full = f64::from(if value < 0.0 { -self.min } else { self.max });
        (f64::from(value) * full).round() as i32
    }

    fn takes(&self, value: f32) -> bool {
        let lowest = if self.min < 0 { -1.0 } else { 0.0 };
        (lowest..=1.0).contains(&value)
    }
}

/// A state the gamepad does not take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unknown(String);

impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unknown {}

/// Everything that is not at rest: code of the button or axis and its value.
type State = BTreeMap<(u16, u16), i32>;

#[derive(Default)]
struct Held {
    state: State,
    until: Option<Instant>,
}

/// The gamepad.
pub struct Gamepad {
    device: InputDevice,
    held: Arc<Mutex<Held>>,
}

impl Gamepad {
    pub fn new(device: InputDevice) -> Gamepad {
        Gamepad {
            device,
            held: Arc::default(),
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The file crosvm makes the input device of (its `custom` device).
    pub fn description() -> Value {
        let buttons: BTreeMap<_, _> = BUTTONS.into_iter().collect();
        let axes: BTreeMap<_, _> = AXES.iter().map(|axis| (axis.name, axis.code)).collect();
        let limits = AXES.iter().map(|axis| {
            // Limits below zero as the 32 bits the guest reads.
            json!({"axis": axis.name, "axis_code": axis.code, "min": axis.min.cast_unsigned(),
                "max": axis.max, "fuzz": axis.fuzz, "flat": axis.flat})
        });
        json!({
            "name": "Luzarix Gamepad",
            "serial_name": "luzarix-gamepad",
            "events": [
                {"event_type": "EV_KEY", "event_type_code": EV_KEY, "supported_events": buttons},
                {"event_type": "EV_ABS", "event_type_code": EV_ABS, "supported_events": axes},
            ],
            "axis_info": limits.collect::<Vec<_>>(),
        })
    }

    /// Puts the gamepad into this state: `buttons` are pressed, `axes` have their values, all else is at rest. An
    /// unknown name or value changes nothing.
    pub fn set(
        &self,
        buttons: &[String],
        axes: &BTreeMap<String, f32>,
        now: Instant,
    ) -> Result<(), Unknown> {
        let state = state(buttons, axes)?;
        let mut held = self.held();
        held.until = (!state.is_empty()).then(|| now + HELD_FOR);
        self.change(&mut held, state);
        Ok(())
    }

    /// Releases what was held too long without being repeated; to be called a few times a second.
    pub fn release_old(&self, now: Instant) {
        let mut held = self.held();
        if held.until.is_some_and(|until| now >= until) {
            held.until = None;
            self.change(&mut held, State::new());
        }
    }

    /// Sends what differs between the held state and `state`, as one report.
    fn change(&self, held: &mut Held, state: State) {
        let released = held.state.keys().filter(|key| !state.contains_key(key));
        let mut events: Vec<Event> = released.map(|&(kind, code)| (kind, code, 0)).collect();
        for (key, value) in &state {
            if held.state.get(key) != Some(value) {
                events.push((key.0, key.1, *value));
            }
        }
        held.state = state;
        if !events.is_empty() {
            events.push((EV_SYN, 0, 0));
            self.device.send(&events);
        }
    }
}

fn state(buttons: &[String], axes: &BTreeMap<String, f32>) -> Result<State, Unknown> {
    let mut state = State::new();
    for name in buttons {
        let button = BUTTONS.iter().find(|(known, _)| known == name);
        let (_, code) = button.ok_or_else(|| unknown("button", name, BUTTONS.map(|b| b.0)))?;
        state.insert((EV_KEY, *code), 1);
    }
    for (name, &value) in axes {
        let axis = AXES.iter().find(|axis| axis.name == name);
        let axis = axis.ok_or_else(|| unknown("axis", name, AXES.map(|a| a.name)))?;
        if !axis.takes(value) {
            let range = if axis.min < 0 { "-1 to 1" } else { "0 to 1" };
            return Err(Unknown(format!("{name} takes {range}, not {value}")));
        }
        let units = axis.units(value);
        if units != 0 {
            state.insert((EV_ABS, axis.code), units);
        }
    }
    Ok(state)
}

fn unknown<const N: usize>(what: &str, name: &str, known: [&str; N]) -> Unknown {
    let known = known.join(", ");
    Unknown(format!("the gamepad has no {what} {name}; it has {known}"))
}

#[cfg(test)]
#[path = "gamepad_tests.rs"]
mod tests;
