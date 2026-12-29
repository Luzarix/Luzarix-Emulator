// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Saving the running Android of a device (ADR 0040): with the end of the device, or under a name while it goes on.

use std::time::Duration;

use luz_api::types::devices::DeviceState;
use serde_json::{Value, json};

use crate::lvmp::CallError;
use crate::supervisor::{STOP_GRACE, Session, Supervisor};
use crate::watch;

/// The runtime gives crosvm three minutes to write the memory of a large device to a slow disk.
const SAVE_TIMEOUT: Duration = Duration::from_secs(200);

impl Supervisor {
    /// Saves the running Android for the next start and ends the device, for the client `by`. Returns once stopped;
    /// a device that could not be saved runs on.
    pub fn suspend(&self, id: &str, by: &str) -> Result<(), CallError> {
        let session = self.session(id).ok_or_else(not_running)?;
        let lvmp = session.lvmp.lock().ok().and_then(|lvmp| lvmp.clone());
        let lvmp = lvmp.ok_or_else(not_running)?;
        self.mark_stopping(&session, by);
        if let Err(error) = lvmp.call("vm.suspend", None, None, SAVE_TIMEOUT) {
            self.runs_on(&session);
            return Err(error);
        }
        if !self.wait_end(id, STOP_GRACE * 3) {
            self.runtime.kill(session.pid);
            self.wait_end(id, STOP_GRACE);
        }
        Ok(())
    }

    /// Saves the running Android and its disk under `name`; the device goes on.
    pub fn save_snapshot(&self, id: &str, name: &str) -> Result<Value, CallError> {
        let params = json!({ "name": name });
        self.call(id, "snapshot.save", Some(params), None, SAVE_TIMEOUT)
    }

    /// Takes `mark_stopping` back.
    fn runs_on(&self, session: &Session) {
        if let Ok(mut stop_by) = session.stop_by.lock() {
            *stop_by = None;
        }
        // A stopping device takes no other state but stopped.
        if let Ok(mut live) = session.live.lock() {
            live.state = DeviceState::Running;
        }
        watch::set_state(self, session, DeviceState::Running, None, None);
    }
}

fn not_running() -> CallError {
    CallError {
        kind: "vm_state".into(),
        message: "the device is not running".into(),
        error: None,
    }
}
