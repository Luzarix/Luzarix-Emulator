// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Which access units still wait for their answer. A decoder says only what comes out; a hidden picture or a damaged part
//! never does, and Android would wait for it until the end of the video.

use std::collections::VecDeque;

/// More pictures than any stream keeps back to put them in order: 16 of them, as pairs of fields.
const LONGEST_WAIT: u32 = 34;

struct Waiting {
    id: u64,
    time: i64,
    /// Pictures shown since the unit went in.
    passed: u32,
}

/// A unit whose picture came out.
#[derive(Debug, PartialEq, Eq)]
pub struct Left {
    pub id: u64,
    pub time: i64,
}

/// The units inside the decoder, oldest first.
#[derive(Default)]
pub struct Ledger {
    waiting: VecDeque<Waiting>,
}

impl Ledger {
    pub fn enter(&mut self, id: u64, time: i64) {
        self.waiting.push_back(Waiting {
            id,
            time,
            passed: 0,
        });
    }

    /// The picture of `time` came out. Its unit, and the units that will have none: `reorders` tells whether pictures may
    /// come in another order than their units, and then only a unit shown before this one is over. The decoder may move
    /// a time a little (Windows' H.264 decoder does it with the first one), so the nearest unit is taken. `None`: no unit
    /// waits.
    pub fn leave(&mut self, time: i64, reorders: bool) -> Option<(Left, Vec<u64>)> {
        let away = |unit: &Waiting| unit.time.abs_diff(time);
        let at = (0..self.waiting.len()).min_by_key(|at| away(&self.waiting[*at]))?;
        let Waiting { id, time, .. } = self.waiting.remove(at)?;
        let mut over = Vec::new();
        let mut place = 0;
        self.waiting.retain_mut(|unit| {
            let earlier = place < at;
            place += 1;
            unit.passed += 1;
            let passed = earlier && (!reorders || unit.time < time) || unit.passed > LONGEST_WAIT;
            if passed {
                over.push(unit.id);
            }
            !passed
        });
        Some((Left { id, time }, over))
    }

    /// The stream ended: what still waits has no picture.
    pub fn close(&mut self) -> Vec<u64> {
        self.waiting.drain(..).map(|unit| unit.id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(id: u64, time: i64, over: &[u64]) -> Option<(Left, Vec<u64>)> {
        Some((Left { id, time }, over.to_vec()))
    }

    #[test]
    fn hidden_pictures_are_over_with_the_next_shown_one() {
        let mut ledger = Ledger::default();
        for id in 1..=3 {
            ledger.enter(id, id as i64 * 10);
        }
        assert_eq!(ledger.leave(10, false), left(1, 10, &[]));
        assert_eq!(ledger.leave(30, false), left(3, 30, &[2]));
        assert_eq!(ledger.leave(20, false), None);
        assert!(ledger.close().is_empty());
    }

    #[test]
    fn a_picture_waits_for_the_ones_shown_before_it() {
        // In: I0 P3 B1 B2; out: 0 1 2 3.
        let mut ledger = Ledger::default();
        for (id, time) in [(1, 0), (2, 30), (3, 10), (4, 20)] {
            ledger.enter(id, time);
        }
        for (id, time) in [(1, 0), (3, 10), (4, 20), (2, 30)] {
            assert_eq!(ledger.leave(time, true), left(id, time, &[]));
        }
    }

    #[test]
    fn a_lost_picture_is_over_when_a_later_one_is_shown() {
        let mut ledger = Ledger::default();
        for (id, time) in [(1, 0), (2, 30), (3, 10), (4, 20)] {
            ledger.enter(id, time);
        }
        assert_eq!(ledger.leave(-1, true), left(1, 0, &[]));
        assert_eq!(ledger.leave(20, true), left(4, 20, &[3]));
        assert_eq!(ledger.close(), [2]);
    }

    #[test]
    fn a_lost_last_picture_is_over_at_last() {
        let mut ledger = Ledger::default();
        ledger.enter(0, 1000);
        let mut over = Vec::new();
        for id in 1..=40 {
            ledger.enter(id, id as i64);
            over.extend(
                ledger
                    .leave(id as i64, true)
                    .map(|left| left.1)
                    .unwrap_or_default(),
            );
        }
        assert_eq!(over, [0]);
    }

    /// Some apps give every unit the time 0: pictures go to the units in their order.
    #[test]
    fn without_times_the_oldest_unit_is_answered() {
        let mut ledger = Ledger::default();
        ledger.enter(1, 0);
        ledger.enter(2, 0);
        assert_eq!(ledger.leave(0, true), left(1, 0, &[]));
        assert_eq!(ledger.leave(0, true), left(2, 0, &[]));
    }
}
