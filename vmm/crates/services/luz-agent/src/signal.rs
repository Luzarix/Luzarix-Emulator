// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A flag threads wait on (Python's `threading.Event`): the stop of a service loop, a wake-up of a poll.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct Signal {
    set: Mutex<bool>,
    changed: Condvar,
}

impl Signal {
    pub fn new() -> Signal {
        Signal::default()
    }

    fn flag(&self) -> MutexGuard<'_, bool> {
        self.set.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self) {
        *self.flag() = true;
        self.changed.notify_all();
    }

    pub fn clear(&self) {
        *self.flag() = false;
    }

    pub fn is_set(&self) -> bool {
        *self.flag()
    }

    /// Waits until the flag is set or `timeout` passes; returns the flag.
    pub fn wait(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut set = self.flag();
        while !*set {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            set = self
                .changed
                .wait_timeout(set, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::*;

    #[test]
    fn waits_end_when_set_or_in_time() {
        let signal = Arc::new(Signal::new());
        assert!(!signal.wait(Duration::from_millis(10)));
        let setter = Arc::clone(&signal);
        let thread = thread::spawn(move || setter.set());
        assert!(signal.wait(Duration::from_secs(5)));
        thread.join().unwrap();
        signal.clear();
        assert!(!signal.is_set());
    }
}
