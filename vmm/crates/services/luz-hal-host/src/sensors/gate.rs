// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! When readings may go to Android.
//!
//! The driver reads a message with its lock held, and takes the length from the header. Of a stream that starts in the
//! middle of a message it reads text as a length and waits for hundreds of megabytes; whoever asks the driver then waits
//! too, and Android does not start. So a message is never cut: nothing is sent while the driver opens its channel, and
//! none is on its way when the machine is saved.

use std::sync::MutexGuard;
use std::time::Duration;

use super::{Inner, SensorsService};

/// How long a sent message may take to reach the driver before the machine stands still.
const ON_ITS_WAY: Duration = Duration::from_millis(50);
/// How long closing the gate waits for a message that is being written: a guest that takes nothing must not stop a save.
const WRITE_LIMIT: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct Gate {
    /// The driver has its channel open and reads.
    listening: bool,
    /// The machine is about to stand still.
    held: bool,
    writing: bool,
}

impl SensorsService {
    fn turn(&self, change: impl FnOnce(&mut Gate)) {
        change(&mut self.lock().gate);
        self.shared.turned.notify_all();
    }

    /// Closes the gate; returns when no message is being written, so the last one is whole.
    fn close(&self, change: impl FnOnce(&mut Gate)) {
        self.turn(change);
        let (mut inner, _) = self
            .shared
            .turned
            .wait_timeout_while(self.lock(), WRITE_LIMIT, |inner| inner.gate.writing)
            .unwrap_or_else(|p| p.into_inner());
        inner.rate_hz = 0.0;
    }

    /// The driver starts: it opens its data channel only after it has the list of sensors.
    pub(super) fn starts(&self) {
        self.close(|gate| gate.listening = false);
    }

    /// The driver has opened its data channel.
    pub(super) fn listens(&self) {
        self.turn(|gate| gate.listening = true);
    }

    /// Android runs, so its driver listens; one that was loaded from a saved state will not say so again.
    pub fn go_on(&self) {
        self.listens();
    }

    /// The machine is about to stand still: returns when no message is on its way, and none is sent until `release`.
    pub fn hold(&self) {
        self.close(|gate| gate.held = true);
        std::thread::sleep(ON_ITS_WAY);
    }

    pub fn release(&self) {
        self.turn(|gate| gate.held = false);
    }

    /// Waits until a message may be sent and marks it as on its way, until `sent`.
    pub(super) fn may_send(&self) {
        let closed = |inner: &mut Inner| !inner.gate.listening || inner.gate.held;
        let mut inner: MutexGuard<'_, Inner> = self
            .shared
            .turned
            .wait_while(self.lock(), closed)
            .unwrap_or_else(|p| p.into_inner());
        inner.gate.writing = true;
    }

    pub(super) fn sent(&self) {
        self.turn(|gate| gate.writing = false);
    }
}
