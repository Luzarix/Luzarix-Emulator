// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What an encoder gives, with the time of the frame it was made of. A hardware encoder often gives a frame's unit with the
//! next call, and two at once when it catches up: a unit that took the time of the call would be a frame late, or share its
//! time with another one, which receivers take for one picture.

use std::collections::VecDeque;

/// One picture as an encoder gives it: the time of its sample, where it has one, and its bytes.
pub(super) type Output = (Option<i64>, Vec<u8>);

/// No encoder holds more frames back; one that leaves frames out and does not say which would let them pile up.
const MOST: usize = 32;

/// One encoded picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// The time that was given with its frame.
    pub time_us: u64,
    pub data: Vec<u8>,
}

/// The frames an encoder has and gave no unit for: their time as a sample, and the one their caller gave.
#[derive(Default)]
pub(super) struct Waiting {
    frames: VecDeque<(i64, u64)>,
    last_us: u64,
}

impl Waiting {
    pub(super) fn given(&mut self, sample_time: i64, time_us: u64) {
        self.frames.push_back((sample_time, time_us));
        if self.frames.len() > MOST {
            self.frames.pop_front();
        }
    }

    pub(super) fn any(&self) -> bool {
        !self.frames.is_empty()
    }

    pub(super) fn units(&mut self, outputs: Vec<Output>) -> Vec<Unit> {
        let units = outputs.into_iter();
        units.map(|(time, data)| self.unit(time, data)).collect()
    }

    /// The unit of the frame `sample_time`; without one, of the frame that waits longest. Units come in the order of
    /// their frames, so an earlier frame that still waits was left out by the encoder.
    fn unit(&mut self, sample_time: Option<i64>, data: Vec<u8>) -> Unit {
        while let Some(&(at, time_us)) = self.frames.front() {
            if sample_time.is_some_and(|time| time < at) {
                break; // more of a frame that has its unit already
            }
            self.frames.pop_front();
            self.last_us = time_us;
            if sample_time.is_none_or(|time| time == at) {
                break;
            }
        }
        Unit {
            time_us: self.last_us,
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting() -> Waiting {
        let mut waiting = Waiting::default();
        for frame in 0..4 {
            waiting.given(frame * 100, 7_000 + frame as u64);
        }
        waiting
    }

    #[test]
    fn a_unit_has_the_time_of_its_own_frame() {
        let mut waiting = waiting();
        let mut time = |sample| waiting.unit(sample, Vec::new()).time_us;
        // Two at once after four frames, and one the encoder left out.
        assert_eq!([time(Some(0)), time(Some(100))], [7_000, 7_001]);
        assert_eq!(time(Some(300)), 7_003);
        assert_eq!(time(Some(300)), 7_003, "more of the same frame");
    }

    #[test]
    fn units_without_a_time_come_in_turn() {
        let mut waiting = waiting();
        let mut time = || waiting.unit(None, Vec::new()).time_us;
        assert_eq!(
            [time(), time(), time(), time()],
            [7_000, 7_001, 7_002, 7_003]
        );
        assert_eq!(time(), 7_003);
    }
}
