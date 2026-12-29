// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Battery of the board (stage A5): the goldfish battery of crosvm (patch 0007) driven by the charge model.
//!
//! crosvm connects to the device's `battery` pipe (`DeviceSpec.pipe`) and reads lines of `key=value` pairs;
//! the guest kernel's `goldfish_battery` driver shows them as `/sys/class/power_supply/battery` and `ac`.
//! The state is kept in `battery.json`, so the level goes on from where it was.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use luz_platform::pipe::PipeListener;
use luz_signals::Error;
use luz_signals::battery::{BatteryState, BatteryStatus, PLUGS, TICK_SECONDS, USAGES, now};

use crate::wire::{self, Log};

/// Seconds between screen-state checks for `auto` usage.
pub const SCREEN_POLL_S: f64 = 20.0;

/// The screen state for `auto` usage: `Ok(None)` when unknown, `Err` when the agent cannot answer.
pub type ScreenFn = Arc<dyn Fn() -> Result<Option<bool>, String> + Send + Sync>;

/// The fields `battery.set` changes; unset ones stay.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BatteryUpdate {
    pub level: Option<f64>,
    pub plugged: Option<String>,
    pub usage: Option<String>,
    pub auto: Option<bool>,
    pub temperature: Option<f64>,
}

struct Shared {
    state: Mutex<BatteryState>,
    changed: Mutex<bool>,
    wake: Condvar,
}

/// Serves the battery pipe of one device and runs its model.
#[derive(Clone)]
pub struct BatteryService {
    path: PathBuf,
    shared: Arc<Shared>,
    log: Log,
}

impl BatteryService {
    /// Loads `battery.json` of `device_dir` (a random cell when there is none), catches up with the time the
    /// device was off, and saves it.
    pub fn open(device_dir: &Path, log: Log) -> Result<BatteryService, Error> {
        let path = device_dir.join("battery.json");
        let mut state = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<BatteryState>(&text).ok())
            .unwrap_or_else(BatteryState::random);
        state.resume(now());
        let shared = Shared {
            state: Mutex::new(state),
            changed: Mutex::new(false),
            wake: Condvar::new(),
        };
        let service = BatteryService {
            path,
            shared: Arc::new(shared),
            log,
        };
        service.save(&service.lock())?;
        Ok(service)
    }

    fn lock(&self) -> MutexGuard<'_, BatteryState> {
        self.shared.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn save(&self, state: &BatteryState) -> Result<(), Error> {
        let text =
            serde_json::to_string_pretty(state).map_err(|e| Error::invalid(e.to_string()))?;
        fs::write(&self.path, text + "\n")?;
        Ok(())
    }

    fn notify(&self) {
        *self
            .shared
            .changed
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = true;
        self.shared.wake.notify_all();
    }

    /// `battery.status`.
    pub fn describe(&self) -> BatteryStatus {
        self.lock().describe()
    }

    /// `battery.set`: host changes; unset fields stay.
    pub fn set(&self, update: &BatteryUpdate) -> Result<BatteryStatus, Error> {
        if let Some(plugged) = update.plugged.as_deref().filter(|p| !PLUGS.contains(p)) {
            return Err(Error::invalid(format!(
                "plugged must be one of {PLUGS:?}, not {plugged}"
            )));
        }
        if let Some(usage) = update.usage.as_deref().filter(|u| !USAGES.contains(u)) {
            return Err(Error::invalid(format!(
                "usage must be one of {USAGES:?}, not {usage}"
            )));
        }
        if update.level.is_some_and(|l| !(0.0..=100.0).contains(&l)) {
            return Err(Error::invalid("level must be 0-100"));
        }
        if update
            .temperature
            .is_some_and(|t| !(-20.0..=70.0).contains(&t))
        {
            return Err(Error::invalid("temperature must be -20..70 °C"));
        }
        let status = {
            let mut state = self.lock();
            if let Some(level) = update.level {
                state.level = level;
                if level >= 100.0 {
                    state.full_since = now();
                }
            }
            if let Some(plugged) = &update.plugged {
                state.plugged = plugged.clone();
            }
            if let Some(usage) = &update.usage {
                state.usage = usage.clone();
            }
            if let Some(auto) = update.auto {
                state.auto = auto;
            }
            if let Some(temperature) = update.temperature {
                state.temperature = temperature;
            }
            state.advance(0.0, now());
            self.save(&state)?;
            state.describe()
        };
        self.notify();
        Ok(status)
    }

    /// One step of the model after `seconds`; logs plugging and unplugging.
    pub fn tick(&self, seconds: f64) {
        let (before, after, level) = {
            let mut state = self.lock();
            let before = state.plugged.clone();
            state.advance(seconds, now());
            let _ = self.save(&state);
            (
                before,
                state.plugged.clone(),
                state.level.round_ties_even() as i64,
            )
        };
        if before != after {
            let what = if after != "none" {
                "plugged in"
            } else {
                "unplugged"
            };
            (self.log)(&format!("battery: {what} at {level} %"));
        }
        self.notify();
    }

    /// One check of the screen state for `auto` usage: an unknown answer keeps the last state; a failure is
    /// logged once (`failed` remembers it).
    pub fn watch_screen_once(&self, screen: &ScreenFn, failed: &mut bool) {
        let on = match screen() {
            Ok(on) => on,
            Err(error) => {
                if !*failed {
                    (self.log)(&format!("battery: screen state unknown ({error})"));
                }
                *failed = true;
                None
            }
        };
        let Some(on) = on else { return };
        let changed = {
            let mut state = self.lock();
            let changed = state.screen_on != on;
            state.screen_on = on;
            changed
        };
        if changed {
            (self.log)(&format!(
                "battery: screen {}",
                if on { "on" } else { "off" }
            ));
        }
    }

    /// Waits until the state changes or a tick passes.
    fn wait_change(&self) {
        let guard = self
            .shared
            .changed
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let (mut changed, _) = self
            .shared
            .wake
            .wait_timeout_while(guard, Duration::from_secs_f64(TICK_SECONDS), |c| !*c)
            .unwrap_or_else(|p| p.into_inner());
        *changed = false;
    }

    /// Writes the battery line to `writer` whenever the state changes (at least every tick) until a write fails.
    pub fn feed(&self, mut writer: impl Write) -> io::Result<()> {
        loop {
            let line = self.lock().line();
            writer.write_all(line.as_bytes())?;
            self.wait_change();
        }
    }

    /// Starts the threads: `battery-model`, `battery-screen` (with `screen`), `battery` (the pipe server).
    pub fn start(&self, pipe_name: &str, screen: Option<ScreenFn>) -> io::Result<()> {
        let model = self.clone();
        wire::spawn("battery-model", move || {
            let mut last = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs_f64(TICK_SECONDS));
                let now = Instant::now();
                model.tick(now.duration_since(last).as_secs_f64());
                last = now;
            }
        })?;
        if let Some(screen) = screen {
            let watcher = self.clone();
            wire::spawn("battery-screen", move || {
                let mut failed = false;
                loop {
                    std::thread::sleep(Duration::from_secs_f64(SCREEN_POLL_S));
                    watcher.watch_screen_once(&screen, &mut failed);
                }
            })?;
        }
        let mut listener = PipeListener::bind(pipe_name)?;
        let server = self.clone();
        wire::spawn("battery", move || {
            while let Ok(stream) = listener.accept() {
                (server.log)("battery: board connected");
                if let Ok((_reader, writer)) = stream.split() {
                    let _ = server.feed(writer);
                }
            }
        })?;
        Ok(())
    }
}
