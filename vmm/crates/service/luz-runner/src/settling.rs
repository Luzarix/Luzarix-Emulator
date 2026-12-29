// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! When Android is done with the work of its first start (ADR 0029). `boot_completed` comes too early for that: the
//! system apps start for the first time right after it. Android's own log tells: it falls silent when they are done.

use std::collections::VecDeque;
use std::time::Duration;

/// The rule, and how long the power-off after it may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settling {
    /// Not before this long after the boot.
    pub at_least: Duration,
    /// Done when the log grew by less than `quiet_bytes` within the last `window`.
    pub window: Duration,
    pub quiet_bytes: u64,
    /// Done anyway after this long: the disk is good, only less of the work is on it.
    pub at_most: Duration,
    pub power_off: Duration,
}

impl Default for Settling {
    /// The logs of 96 first starts were quiet by this rule 76 s after the boot (median; 90 % within 108 s; ADR 0029).
    fn default() -> Settling {
        Settling {
            at_least: Duration::from_secs(60),
            window: Duration::from_secs(30),
            quiet_bytes: 60_000,
            at_most: Duration::from_secs(600),
            power_off: Duration::from_secs(90),
        }
    }
}

/// Follows the size of a device's log after its boot.
pub struct Watch {
    rule: Settling,
    /// Time after the boot → size of the log; the first one is the newest that is at least `window` old.
    samples: VecDeque<(Duration, u64)>,
}

impl Watch {
    pub fn new(rule: Settling) -> Watch {
        Watch {
            rule,
            samples: VecDeque::new(),
        }
    }

    /// Takes the log's size `at` this long after the boot; whether Android is done.
    pub fn done(&mut self, at: Duration, logged: u64) -> bool {
        // A log that shrank was turned at its bound: that is no silence, the window begins again.
        if self.samples.back().is_some_and(|last| logged < last.1) {
            self.samples.clear();
        }
        self.samples.push_back((at, logged));
        let old = |sample: &(Duration, u64)| at.saturating_sub(sample.0) >= self.rule.window;
        while self.samples.get(1).is_some_and(old) {
            self.samples.pop_front();
        }
        let quiet = self.samples.front().is_some_and(|first| {
            old(first) && logged.saturating_sub(first.1) < self.rule.quiet_bytes
        });
        at >= self.rule.at_most || (at >= self.rule.at_least && quiet)
    }

    /// How far the wait is, in percent of the shortest one; 99 while it takes longer.
    pub fn percent(&self, at: Duration) -> u8 {
        let whole = self.rule.at_least.max(self.rule.window).as_millis().max(1);
        (at.as_millis() * 100 / whole).min(99) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The second at which a log of `bytes(second)` counts as quiet.
    fn quiet_at(bytes: impl Fn(u64) -> u64) -> u64 {
        let mut watch = Watch::new(Settling::default());
        let mut logged = 0;
        (0..=1000)
            .find(|second| {
                logged += bytes(*second);
                watch.done(Duration::from_secs(*second), logged)
            })
            .unwrap_or(u64::MAX)
    }

    #[test]
    fn waits_for_the_log_to_fall_silent() {
        assert_eq!(quiet_at(|_| 0), 60);
        // Busy for 100 s, then a line now and then: done once the window has only those.
        let settles = quiet_at(|second| if second < 100 { 50_000 } else { 300 });
        assert!((128..=131).contains(&settles), "{settles}");
    }

    #[test]
    fn a_log_that_never_falls_silent_ends_the_wait_at_the_limit() {
        assert_eq!(quiet_at(|_| 50_000), 600);
    }

    #[test]
    fn a_log_turned_at_its_bound_is_not_silence() {
        let mut watch = Watch::new(Settling::default());
        let mut done = |second, logged| watch.done(Duration::from_secs(second), logged);
        for second in 0..100 {
            assert!(!done(second, second * 50_000));
        }
        // Turned: the size starts again, then little is added.
        for second in 100..130 {
            assert!(!done(second, (second - 100) * 100), "{second}");
        }
        assert!(done(130, 3_000));
    }

    #[test]
    fn percent_grows_to_99() {
        let watch = Watch::new(Settling::default());
        let at = |seconds| watch.percent(Duration::from_secs(seconds));
        assert_eq!((at(0), at(30), at(60), at(500)), (0, 50, 99, 99));
    }
}
