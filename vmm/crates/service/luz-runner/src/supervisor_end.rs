// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Ending running devices: a client's stop or kill, and the service's end of a device that does not respond.

use std::thread;
use std::time::{Duration, Instant};

use luz_api::types::devices::{DeviceState, StopCause};
use serde_json::json;

use super::{RunError, STOP_GRACE, Session, Supervisor};
use crate::watch;

impl Supervisor {
    /// Asks Android to shut down for the client `by`; kills the runtime after `timeout`. Returns once stopped.
    pub fn stop(&self, id: &str, by: &str, timeout: Duration) -> Result<(), RunError> {
        let session = self
            .session(id)
            .ok_or_else(|| RunError::State("the device is not running".into()))?;
        self.mark_stopping(&session, by);
        let lvmp = session.lvmp.lock().ok().and_then(|lvmp| lvmp.clone());
        if let Some(lvmp) = lvmp {
            let params = json!({ "timeout_ms": timeout.as_millis() as u64 });
            let _ = lvmp.call("vm.shutdown", Some(params), None, timeout);
        }
        if !self.wait_end(id, timeout + STOP_GRACE) {
            self.runtime.kill(session.pid);
            self.wait_end(id, STOP_GRACE);
        }
        Ok(())
    }

    /// Ends the runtime at once for the client `by`. Returns once stopped.
    pub fn kill(&self, id: &str, by: &str) -> Result<(), RunError> {
        let session = self
            .session(id)
            .ok_or_else(|| RunError::State("the device is not running".into()))?;
        self.mark_stopping(&session, by);
        self.runtime.kill(session.pid);
        self.wait_end(id, STOP_GRACE * 2);
        Ok(())
    }

    /// Ends the runtime of a booted device that does not respond; the end is told as `not_responding`, not as a
    /// client's stop. False when nothing runs there or somebody already stops it.
    pub fn end_unresponsive(&self, id: &str) -> bool {
        let Some(session) = self.session(id) else {
            return false;
        };
        if session.stop_by.lock().is_ok_and(|by| by.is_some()) {
            return false;
        }
        if let Ok(mut forced) = session.forced.lock() {
            *forced = Some(StopCause::NotResponding);
        }
        self.runtime.kill(session.pid);
        true
    }

    pub(crate) fn mark_stopping(&self, session: &Session, by: &str) {
        if let Ok(mut stop_by) = session.stop_by.lock() {
            *stop_by = Some(by.into());
        }
        watch::set_state(self, session, DeviceState::Stopping, None, None);
    }

    /// Waits until the device's watch thread has ended its session.
    pub(crate) fn wait_end(&self, id: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while self.session(id).is_some() {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(100));
        }
        true
    }
}
