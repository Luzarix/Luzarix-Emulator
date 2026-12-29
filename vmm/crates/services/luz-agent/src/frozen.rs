// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whether a device is frozen (ADR 0046): the agent answered nothing for 60 s though it was asked every 5 s, and for
//! the last 30 s ADB's service in the guest (or, where that cannot be asked, the console) did not answer either. No clock and no I/O of its own: it gets the time and
//! the answers. When in doubt, not frozen.

use std::time::Duration;

/// How often a sample comes.
pub const EVERY: Duration = Duration::from_secs(5);
const AGENT_SILENT: Duration = Duration::from_secs(60);
const ADB_SILENT: Duration = Duration::from_secs(30);
/// A sample that comes later than this after its time means that the host slept or was too busy to judge.
const LATE: Duration = Duration::from_secs(5);

/// What the second path said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adb {
    Answered,
    Silent,
    /// Nothing could be asked (another client holds ADB's connection, and the console never talked).
    Unknown,
}

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Time since any fixed start.
    pub now: Duration,
    /// The device has booted, runs, and is not paused, saved or restored.
    pub watched: bool,
    /// The agent answered something since the previous sample.
    pub agent_answered: bool,
    /// `None` when ADB was not asked ([`Freeze::wants_adb`]).
    pub adb: Option<Adb>,
    /// We gave the device less of the processor (ADR 0030): on a busy computer its silence is our doing.
    pub lowered: bool,
}

#[derive(Debug, Default)]
pub struct Freeze {
    last: Option<Duration>,
    /// The last time each path was fine, or counting began.
    agent_fine: Duration,
    adb_fine: Duration,
    /// An agent that never answered says nothing by its silence.
    heard: bool,
    reported: bool,
    doubted: bool,
}

impl Freeze {
    /// Whether ADB is worth asking now: only once the agent has been silent for a while.
    pub fn wants_adb(&self, now: Duration, agent_answered: bool) -> bool {
        self.heard && !agent_answered && now.saturating_sub(self.agent_fine) >= ADB_SILENT
    }

    /// Whether both paths are silent and the freeze is not told yet: the device needs its usual share of the
    /// processor, or its silence says nothing.
    pub fn doubted(&self) -> bool {
        self.doubted
    }

    /// Takes a sample; true once for each freeze.
    pub fn step(&mut self, sample: Sample) -> bool {
        let now = sample.now;
        let silent = sample.adb == Some(Adb::Silent);
        self.doubted = false;
        let late = self
            .last
            .is_none_or(|last| now.saturating_sub(last) > EVERY + LATE);
        self.last = Some(now);
        self.heard |= sample.agent_answered;
        if late || !sample.watched || sample.agent_answered {
            self.agent_fine = now;
            self.adb_fine = now;
            self.reported = false;
            return false;
        }
        if !silent || sample.lowered {
            self.adb_fine = now;
        }
        let frozen = self.heard
            && !self.reported
            && now.saturating_sub(self.agent_fine) >= AGENT_SILENT
            && now.saturating_sub(self.adb_fine) >= ADB_SILENT;
        self.reported |= frozen;
        self.doubted = silent && !self.reported;
        frozen
    }
}

#[cfg(test)]
#[path = "frozen_tests.rs"]
mod tests;
