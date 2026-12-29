// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the device's window on the host follows (ADR 0035): how the picture is turned and that the clipboard changed. The
//! input method `luzarix-ime` reports both (`ime.rs`); the host asks for the next change on a session of its own and
//! waits there.
//!
//! `events.next {after?, wait_ms?}` → `{seq, rotation, clipboard}`: at once when something changed after entry `after`,
//! else when it does or after `wait_ms`. `rotation` is Android's (0–3, quarter turns), null while it is not known;
//! `clipboard` is null or `{seq, characters, sensitive}` of the last text an app of the device copied.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::ops::{Outcome, run};

const LONGEST_WAIT_MS: u64 = 60_000;
/// Android turns the picture within this time when the app in front allows it.
const TURN_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Clone, Default)]
struct State {
    seq: u64,
    rotation: Option<u64>,
    clipboard: Option<Value>,
}

pub struct Events {
    state: Mutex<State>,
    changed: Condvar,
}

pub static EVENTS: Events = Events::new();

impl Events {
    const fn new() -> Self {
        Self { state: Mutex::new(State { seq: 0, rotation: None, clipboard: None }), changed: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One `{"event", "value", …}` line of the input method.
    pub fn note(&self, line: &Value) {
        let Some(value) = line.get("value").and_then(Value::as_u64) else { return };
        let mut state = self.lock();
        match line.get("event").and_then(Value::as_str) {
            Some("rotation") if value < 4 && state.rotation != Some(value) => {
                state.seq += 1;
                state.rotation = Some(value);
            }
            Some("clipboard") => {
                state.seq += 1;
                let sensitive = line.get("sensitive").and_then(Value::as_bool) == Some(true);
                state.clipboard = Some(json!({"seq": state.seq, "characters": value, "sensitive": sensitive}));
            }
            _ => return,
        }
        drop(state);
        self.changed.notify_all();
    }

    /// The state once `done` says so, or after `wait`.
    fn wait(&self, wait: Duration, done: impl Fn(&State) -> bool) -> State {
        let until = Instant::now() + wait;
        let mut state = self.lock();
        while !done(&state) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = self.changed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        state.clone()
    }

    fn next(&self, params: &Value) -> Outcome {
        let number = |name: &str| match params.get(name) {
            None | Some(Value::Null) => Ok(0),
            Some(value) => value.as_u64().ok_or(("invalid_params", format!("{name} must be a number"))),
        };
        let (after, wait) = (number("after")?, number("wait_ms")?.min(LONGEST_WAIT_MS));
        // An entry of a former run of the agent is higher than any of this one: the host starts over.
        let state = self.wait(Duration::from_millis(wait), |state| state.seq != after);
        Ok(json!({"seq": state.seq, "rotation": state.rotation, "clipboard": state.clipboard}))
    }
}

/// `events.next`.
pub fn next(params: &Value) -> Outcome {
    EVENTS.next(params)
}

/// `display.rotate {rotation}`: turns the picture (0–3) and keeps it so; null gives it back to the device's sensors. The
/// result is how it is turned then: an app that fixes its orientation, as the home screen does, keeps it.
pub fn rotate(params: &Value) -> Outcome {
    let wanted = match params.get("rotation") {
        Some(Value::Null) => None,
        Some(value) => Some(value.as_u64().filter(|r| *r < 4).ok_or(("invalid_params", "rotation is 0-3".to_owned()))?),
        None => return Err(("invalid_params", "rotation is missing".to_owned())),
    };
    let Some(rotation) = wanted else {
        run("/system/bin/cmd", &["window", "user-rotation", "free"])?;
        return Ok(json!({"rotation": EVENTS.lock().rotation}));
    };
    run("/system/bin/cmd", &["window", "user-rotation", "lock", &rotation.to_string()])?;
    let state = EVENTS.wait(TURN_TIMEOUT, |state| state.rotation == Some(rotation));
    Ok(json!({"rotation": state.rotation}))
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn a_change_is_told_at_once_and_only_once() {
        let events = Events::new();
        let next = |after: u64, wait_ms: u64| events.next(&json!({"after": after, "wait_ms": wait_ms})).unwrap();
        assert_eq!(next(0, 0), json!({"seq": 0, "rotation": null, "clipboard": null}));
        events.note(&json!({"event": "rotation", "value": 1}));
        events.note(&json!({"event": "rotation", "value": 1}));
        assert_eq!(next(0, 60_000)["rotation"], 1);
        assert_eq!(next(1, 10)["seq"], 1, "the same state is no change");
        thread::scope(|scope| {
            let waiting = scope.spawn(|| next(1, 60_000));
            events.note(&json!({"event": "clipboard", "value": 12, "sensitive": true}));
            let clipboard = json!({"seq": 2, "characters": 12, "sensitive": true});
            assert_eq!(waiting.join().unwrap()["clipboard"], clipboard);
        });
        assert_eq!(next(900, 60_000)["seq"], 2, "the agent started again");
    }

    #[test]
    fn what_makes_no_sense_changes_nothing() {
        let events = Events::new();
        for line in [json!({"event": "rotation", "value": 7}), json!({"event": "rain", "value": 1}), json!({})] {
            events.note(&line);
        }
        assert_eq!(events.lock().seq, 0);
        assert!(events.next(&json!({"after": "x"})).is_err());
        assert_eq!(rotate(&json!({"rotation": 4})).unwrap_err().0, "invalid_params");
        assert_eq!(rotate(&json!({})).unwrap_err().0, "invalid_params");
    }
}
