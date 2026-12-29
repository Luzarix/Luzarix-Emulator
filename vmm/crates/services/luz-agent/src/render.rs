// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The render rate follows who watches the device (ADR 0022).
//!
//! The display keeps its one mode; Android renders on a divisor of it when `Settings.System.peak_refresh_rate`
//! caps the render frame rate (not below 20 Hz). The runtime picks the power mode from what it sees itself:
//! - **watched**: a consumer stays registered in the device's frame ring (`docs/frames.md`) → `performance`;
//! - **driven**: no viewer, but a client worked with the device in the last 30 s (an LVMP call, an ADB command,
//!   ADR 0030), or such a call still runs → `balanced`;
//! - otherwise **idle** → `eco`;
//!
//! never below the device's `power_mode` (the floor), or the mode a client pinned (LVMP 1.9
//! `vm.power_mode.set`). A higher mode is taken at once, a lower one after 10 s in it.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::Log;
use crate::error::AgentError;
pub use crate::power_mode::{PowerMode, UnknownMode};
use crate::signal::Signal;

pub const POLL: Duration = Duration::from_millis(500);
pub const DRIVEN_S: f64 = 30.0;
pub const DOWN_AFTER_S: f64 = 10.0;
/// SurfaceFlinger renders no slower on a divisor of the mode.
const MIN_RENDER_HZ: u32 = 20;

/// The rates of a device's display (ADR 0042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayRates {
    /// The display's own mode.
    pub display_hz: u32,
    /// Android renders no faster than this.
    pub most_hz: u32,
}

impl DisplayRates {
    /// What `display.refresh_hz` asks for: below 60 it caps the frames of a 60 Hz display.
    pub fn of(refresh_hz: u32) -> DisplayRates {
        DisplayRates {
            display_hz: refresh_hz.max(60),
            most_hz: refresh_hz,
        }
    }

    fn render_hz(self, mode: PowerMode) -> u32 {
        render_hz(mode, self.display_hz).min(self.most_hz)
    }
}

/// The render rate of `mode` on a display mode of `display_hz`: a divisor of it, not below 20 Hz.
pub fn render_hz(mode: PowerMode, display_hz: u32) -> u32 {
    let mut divisor = mode.divisor();
    while divisor > 1 && f64::from(display_hz) / f64::from(divisor) < f64::from(MIN_RENDER_HZ) {
        divisor -= 1;
    }
    (f64::from(display_hz) / f64::from(divisor)).round_ties_even() as u32
}

/// The agent's `settings.put` params that cap Android's render rate at `hz` (0: no cap).
pub fn setting_params(hz: u32) -> Value {
    json!({"namespace": "system", "key": "peak_refresh_rate", "value": hz.to_string()})
}

/// `vm.power_mode.set` result and `vm.status` `power` (LVMP 1.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PowerStatus {
    pub mode: PowerMode,
    pub pinned: bool,
    pub watched: bool,
    pub floor: PowerMode,
    pub render_hz: u32,
}

/// Who is registered in the frame ring now (process ids).
pub type Consumers = Box<dyn Fn() -> HashSet<u32> + Send + Sync>;
/// Asks Android for a render rate (0: no cap).
pub type Apply = Box<dyn Fn(u32) -> Result<(), AgentError> + Send + Sync>;
/// Monotonic seconds.
pub type Clock = Box<dyn Fn() -> f64 + Send + Sync>;

#[derive(Default)]
struct State {
    pinned: Option<PowerMode>,
    mode: Option<PowerMode>,
    watched: bool,
    seen: HashSet<u32>,
    driven_at: Option<f64>,
    /// Calls that run now: a long one keeps the device driven.
    calls: usize,
    lower_since: Option<f64>,
}

/// A client's call that runs ([`RenderRate::call`]).
pub struct Driving(Arc<RenderRate>);

impl Drop for Driving {
    fn drop(&mut self) {
        self.0.count(-1);
    }
}

/// Chooses the power mode and asks Android for its render rate.
pub struct RenderRate {
    consumers: Consumers,
    floor: PowerMode,
    apply: Apply,
    log: Log,
    rates: DisplayRates,
    clock: Clock,
    state: Mutex<State>,
    /// One poll at a time. `state` is not held while Android is asked, so input calls never wait for it.
    stepping: Mutex<()>,
    wake: Signal,
}

fn monotonic() -> Clock {
    let origin = Instant::now();
    Box::new(move || origin.elapsed().as_secs_f64())
}

impl RenderRate {
    pub fn new(
        consumers: Consumers,
        floor: PowerMode,
        apply: Apply,
        log: Log,
        rates: DisplayRates,
    ) -> RenderRate {
        RenderRate::with_clock(consumers, floor, apply, log, rates, monotonic())
    }

    pub fn with_clock(
        consumers: Consumers,
        floor: PowerMode,
        apply: Apply,
        log: Log,
        rates: DisplayRates,
        clock: Clock,
    ) -> RenderRate {
        RenderRate {
            consumers,
            floor,
            apply,
            log,
            rates,
            clock,
            state: Mutex::new(State::default()),
            stepping: Mutex::new(()),
            wake: Signal::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The mode Android renders at; `None` until applied.
    pub fn mode(&self) -> Option<PowerMode> {
        self.state().mode
    }

    pub fn watched(&self) -> bool {
        self.state().watched
    }

    /// A client works with the device: `balanced` at least for the next 30 s.
    pub fn drive(&self) {
        self.count(0);
    }

    /// A client's call begins; the device stays driven until 30 s after the returned value is dropped.
    pub fn call(self: &Arc<Self>) -> Driving {
        self.count(1);
        Driving(Arc::clone(self))
    }

    fn count(&self, calls: isize) {
        let mut state = self.state();
        state.calls = state.calls.saturating_add_signed(calls);
        state.driven_at = Some((self.clock)());
        if state.mode.is_some_and(|mode| mode < PowerMode::Balanced) {
            self.wake.set();
        }
    }

    /// A client works with the device now, or did in the last 30 s.
    pub fn driven(&self) -> bool {
        self.is_driven(&self.state())
    }

    fn is_driven(&self, state: &State) -> bool {
        let recently = |at: f64| (self.clock)() - at < DRIVEN_S;
        state.calls > 0 || state.driven_at.is_some_and(recently)
    }

    /// The lowest mode of the device now: the pinned one, otherwise its floor.
    pub fn lowest(&self) -> PowerMode {
        self.state().pinned.unwrap_or(self.floor)
    }

    /// Pins a mode (`None` lets the rate follow the watchers again).
    pub fn pin(&self, mode: Option<PowerMode>) -> PowerStatus {
        self.state().pinned = mode;
        self.wake.set();
        self.status()
    }

    fn wanted(&self, state: &State) -> PowerMode {
        if let Some(pinned) = state.pinned {
            return pinned;
        }
        let seen = if state.watched {
            PowerMode::Performance
        } else if self.is_driven(state) {
            PowerMode::Balanced
        } else {
            PowerMode::Eco
        };
        seen.max(self.floor)
    }

    /// One poll: who watches, which mode; applies a change. Returns the new mode.
    pub fn step(&self) -> Result<Option<PowerMode>, AgentError> {
        let _poll = self.stepping.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(target) = self.change((self.consumers)()) else {
            return Ok(None);
        };
        let hz = self.rates.render_hz(target);
        (self.apply)(if hz >= self.rates.display_hz { 0 } else { hz })?;
        let mut state = self.state();
        let previous = state.mode.replace(target);
        let pinned = if state.pinned.is_some() {
            ", pinned"
        } else {
            ""
        };
        let watched = if state.watched { ", watched" } else { "" };
        drop(state);
        let was = previous.map_or("not set", PowerMode::name);
        (self.log)(&format!(
            "render rate {hz} Hz ({}{pinned}{watched}; was {was})",
            target.name()
        ));
        Ok(Some(target))
    }

    /// The mode to apply now, with `consumers` registered at this poll; `None` to stay as it is.
    fn change(&self, consumers: HashSet<u32>) -> Option<PowerMode> {
        let mut state = self.state();
        let before = std::mem::replace(&mut state.seen, consumers);
        // Registered in two polls in a row: a viewer, not a screenshot.
        state.watched = !before.is_disjoint(&state.seen);
        let target = self.wanted(&state);
        if state.mode.is_some_and(|mode| target < mode) && state.pinned.is_none() {
            let since = *state.lower_since.get_or_insert((self.clock)());
            if (self.clock)() - since < DOWN_AFTER_S {
                return None;
            }
        }
        state.lower_since = None;
        (Some(target) != state.mode).then_some(target)
    }

    /// Polls until `stopping`; a failed apply is tried again at the next poll.
    pub fn run(&self, stopping: &Signal) {
        while !stopping.is_set() {
            if let Err(error) = self.step() {
                (self.log)(&format!("render rate: {error}"));
            }
            self.wake.wait(POLL);
            self.wake.clear();
        }
    }

    /// A pinned mode counts from the call that pinned it: Android follows within the next poll.
    pub fn status(&self) -> PowerStatus {
        let state = self.state();
        let mode = state.pinned.or(state.mode);
        let mode = mode.unwrap_or(PowerMode::Performance);
        PowerStatus {
            mode,
            pinned: state.pinned.is_some(),
            watched: state.watched,
            floor: self.floor,
            render_hz: self.rates.render_hz(mode),
        }
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
