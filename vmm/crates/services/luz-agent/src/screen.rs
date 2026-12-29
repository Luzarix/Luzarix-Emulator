// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Keeps the display on (device spec `keep_screen_on`: devices shown in a window, the Emulator Manager's).
//!
//! Layers, lowest first (ADR 0007, 0008):
//! - the image: the overlay `LuzarixScreenKeptOn` (`androidboot.luzarix.screen=kept_on`) makes the power key's
//!   short press do nothing and turns off the fade to black;
//! - the board: the power and sleep keys ([`SLEEP_KEYS`]) are not pressed on such a device (the handlers refuse
//!   them);
//! - Android's settings: the screen-off timeout at its maximum, no screen saver;
//! - a safety net: whatever still puts Android to sleep is found by the agent's power state, asked every two
//!   seconds, and woken with the wake-up key (`KEY_WAKEUP`, 143, through the caller's `wake`). Nobody sees the screen
//!   of a device that is not used, so it is asked every 20 seconds then (ADR 0054).

use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::Log;
use crate::client::{Agent, truthy};
use crate::signal::Signal;

pub const SETTINGS: [(&str, &str, &str); 3] = [
    ("system", "screen_off_timeout", "2147483647"),
    ("secure", "screensaver_enabled", "0"),
    ("secure", "screensaver_activate_on_sleep", "0"),
];
pub const CHECK_EVERY: Duration = Duration::from_secs(2);
const CHECK_IDLE_EVERY: Duration = Duration::from_secs(20);
const WAKE_AGAIN_AFTER: Duration = Duration::from_secs(1);
const POWER_TIMEOUT: Duration = Duration::from_secs(10);
/// The Linux key that wakes the display.
pub const WAKE_KEY: u16 = 143;
/// Keys that would turn the screen off; the board does not press them on a device that keeps it on.
pub const SLEEP_KEYS: [&str; 2] = ["KEY_POWER", "KEY_SLEEP"];

pub struct ScreenKeeper {
    agent: Arc<dyn Agent>,
    wake: Box<dyn Fn() + Send + Sync>,
    idle: Box<dyn Fn() -> bool + Send + Sync>,
    log: Log,
    stop: Signal,
    last_wake: Mutex<Option<Instant>>,
    wakeups: AtomicU64,
}

impl ScreenKeeper {
    /// `wake` presses [`WAKE_KEY`] on the board's keyboard; `idle` says that nobody uses the device.
    pub fn new(
        agent: Arc<dyn Agent>,
        wake: Box<dyn Fn() + Send + Sync>,
        idle: Box<dyn Fn() -> bool + Send + Sync>,
        log: Log,
    ) -> Arc<ScreenKeeper> {
        Arc::new(ScreenKeeper {
            agent,
            wake,
            idle,
            log,
            stop: Signal::new(),
            last_wake: Mutex::new(None),
            wakeups: AtomicU64::new(0),
        })
    }

    /// Applies the settings (the agent is connected) and starts watching the display.
    pub fn start(self: &Arc<Self>) -> io::Result<JoinHandle<()>> {
        for (namespace, key, value) in SETTINGS {
            let params = json!({"namespace": namespace, "key": key, "value": value});
            if let Err(error) = self.agent.call("settings.put", params, crate::CALL_TIMEOUT) {
                (self.log)(&format!(
                    "screen: {key} not set ({error}); the watch still wakes the screen"
                ));
            }
        }
        let keeper = Arc::clone(self);
        let watch = thread::Builder::new()
            .name("screen-keeper".to_string())
            .spawn(move || keeper.watch())?;
        (self.log)("screen: kept on");
        Ok(watch)
    }

    /// The device is shutting down: its display going off is no longer answered.
    pub fn stop(&self) {
        self.stop.set();
    }

    /// How many times the display was woken.
    pub fn wakeups(&self) -> u64 {
        self.wakeups.load(Ordering::Relaxed)
    }

    fn watch(&self) {
        let mut checked = Instant::now();
        while !self.stop.wait(CHECK_EVERY) {
            if due(checked.elapsed(), (self.idle)()) {
                checked = Instant::now();
                self.check();
            }
        }
    }

    /// One look at the power state; wakes an asleep display.
    pub fn check(&self) {
        if let Ok(state) = self.agent.call("power.state", json!({}), POWER_TIMEOUT)
            && state.is_object()
            && !truthy(state.get("awake").unwrap_or(&serde_json::Value::Null))
        {
            self.wake_up("asleep");
        }
    }

    fn wake_up(&self, reason: &str) {
        let now = Instant::now();
        {
            let mut last = self
                .last_wake
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if last.is_some_and(|at| now.duration_since(at) < WAKE_AGAIN_AFTER) {
                return;
            }
            *last = Some(now);
        }
        (self.wake)();
        self.wakeups.fetch_add(1, Ordering::Relaxed);
        (self.log)(&format!("screen: woken up ({reason})"));
    }
}

/// Whether the display is looked at, `since` the last look.
fn due(since: Duration, idle: bool) -> bool {
    !idle || since >= CHECK_IDLE_EVERY
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::*;
    use crate::testing::{FakeAgent, refused};

    #[test]
    fn the_display_of_a_device_nobody_uses_is_looked_at_less() {
        assert!(due(Duration::from_secs(2), false));
        assert!(!due(Duration::from_secs(18), true));
        assert!(due(Duration::from_secs(20), true));
    }

    #[test]
    fn settings_are_applied_and_a_sleeping_screen_is_woken_once_a_second() {
        let awake = Arc::new(AtomicBool::new(true));
        let state = Arc::clone(&awake);
        let agent = FakeAgent::new(move |method, _| match method {
            "power.state" => Ok(json!({"awake": state.load(Ordering::SeqCst)})),
            "settings.put" => Err(refused("internal_error")),
            _ => Ok(json!({})),
        });
        let pressed = Arc::new(AtomicU64::new(0));
        let presses = Arc::clone(&pressed);
        let notes = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&notes);
        let keeper = ScreenKeeper::new(
            agent.clone(),
            Box::new(move || {
                presses.fetch_add(1, Ordering::SeqCst);
            }),
            Box::new(|| false),
            Arc::new(move |line| log.lock().unwrap().push(line.to_string())),
        );
        let watch = keeper.start().unwrap();
        keeper.stop();
        watch.join().unwrap();
        assert_eq!(agent.methods(), ["settings.put"; 3]);
        assert_eq!(
            notes.lock().unwrap()[0],
            "screen: screen_off_timeout not set (x); the watch still wakes the screen"
        );
        keeper.check();
        assert_eq!(pressed.load(Ordering::SeqCst), 0);
        awake.store(false, Ordering::SeqCst);
        keeper.check();
        keeper.check();
        assert_eq!((pressed.load(Ordering::SeqCst), keeper.wakeups()), (1, 1));
        assert_eq!(
            notes.lock().unwrap().last().unwrap(),
            "screen: woken up (asleep)"
        );
    }
}
