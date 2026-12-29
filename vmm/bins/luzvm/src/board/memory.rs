// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! An idle device gives memory back: after a few minutes by itself (ADR 0054), sooner when the computer runs short of
//! it (ADR 0039).
//!
//! The guest makes free memory of files it can read again and of pages it can pack, and the balloon reports that
//! (ADR 0034). No app is closed.

use std::time::{Duration, Instant};

use luz_agent::{Agent, AgentErrorKind};
use luz_platform::usage::{HostMemory, host_memory};
use serde_json::{Value, json};

use super::parts::Parts;

const LOOK_EVERY: Duration = Duration::from_secs(5);
const TIMEOUT: Duration = Duration::from_secs(20);
/// Replaces the limit below which the computer runs short, in MiB.
const LIMIT_VARIABLE: &str = "LUZ_LOW_MEMORY_MIB";
const MIB: u64 = 1 << 20;

/// The computer runs short with less than an eighth of its memory left, on a big one with less than 2 GiB.
fn runs_short(host: HostMemory, limit_mib: Option<u64>) -> bool {
    let limit = limit_mib.map(|mib| mib.saturating_mul(MIB));
    host.available_bytes < limit.unwrap_or((host.total_bytes / 8).min(2048 * MIB))
}

/// How long a device has to be idle before it is asked, and how long it is left alone afterwards.
struct Pace {
    /// On top of the 10 s after which the device counts as idle (`power.rs`).
    idle_for: Duration,
    /// Android needs time to fill its memory again; asking sooner would only make it read its files over and over.
    again_after: Duration,
}

const SHORT: Pace = Pace {
    idle_for: Duration::from_secs(60),
    again_after: Duration::from_secs(10 * 60),
};
const ENOUGH: Pace = Pace {
    idle_for: Duration::from_secs(2 * 60),
    again_after: Duration::from_secs(30 * 60),
};

/// When a device may be asked.
#[derive(Default)]
struct Turn {
    idle_since: Option<Instant>,
    asked: Option<Instant>,
}

impl Turn {
    /// Since when the device has been idle, if it is now.
    fn follow(&mut self, idle: bool, now: Instant) {
        self.idle_since = idle.then(|| self.idle_since.unwrap_or(now));
    }

    /// Whether the device has been idle long enough for `pace`, and was not asked lately.
    fn has_come(&self, pace: &Pace, now: Instant) -> bool {
        let idle = self
            .idle_since
            .is_some_and(|since| now - since >= pace.idle_for);
        idle && self
            .asked
            .is_none_or(|asked| now - asked >= pace.again_after)
    }
}

/// Looks after the memory until the device stops; ends at once with an agent that cannot give any back.
pub fn follow(parts: &Parts) {
    let limit = std::env::var(LIMIT_VARIABLE).ok();
    let limit = limit.and_then(|text| text.parse().ok());
    let mut turn = Turn::default();
    while !parts.stopping.wait(LOOK_EVERY) {
        let now = Instant::now();
        turn.follow(parts.power.idle(), now);
        if !turn.has_come(&SHORT, now) {
            continue;
        }
        let Ok(host) = host_memory() else {
            return;
        };
        let short = runs_short(host, limit);
        if !short && !turn.has_come(&ENOUGH, now) {
            continue;
        }
        turn.asked = Some(now);
        match parts.agent.call("memory.give_back", json!({}), TIMEOUT) {
            Ok(given) => (parts.log)(&line(host, short, &given)),
            Err(error) if error.kind == AgentErrorKind::NotSupported => return,
            Err(error) => (parts.log)(&format!("memory: {error}")),
        }
    }
}

fn line(host: HostMemory, short: bool, given: &Value) -> String {
    let (left, all) = (host.available_bytes / MIB, host.total_bytes / MIB);
    let freed = given["freed_kb"].as_u64().unwrap_or(0) / 1024;
    let why = if short { "is short" } else { "idle device" };
    format!("memory: {why}, the computer has {left} of {all} MiB left; {freed} MiB given back")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(total_gib: u64, available_mib: u64) -> HostMemory {
        HostMemory {
            total_bytes: total_gib * 1024 * MIB,
            available_bytes: available_mib * MIB,
        }
    }

    #[test]
    fn short_is_an_eighth_or_two_gib_or_what_the_user_says() {
        assert!(runs_short(host(8, 1023), None));
        assert!(!runs_short(host(8, 1024), None));
        assert!(runs_short(host(64, 2047), None));
        assert!(!runs_short(host(64, 2048), None));
        assert!(runs_short(host(64, 20_000), Some(30_000)));
        assert!(!runs_short(host(8, 10), Some(0)));
    }

    #[test]
    fn only_a_device_left_alone_is_asked_and_not_soon_again() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut turn = Turn::default();
        let mut come = |idle, seconds| {
            turn.follow(idle, at(seconds));
            [&SHORT, &ENOUGH].map(|pace| turn.has_come(pace, at(seconds)))
        };
        assert_eq!(come(true, 0), [false, false]);
        assert_eq!(come(true, 59), [false, false]);
        assert_eq!(come(true, 119), [true, false]);
        assert_eq!(come(true, 120), [true, true]);
        assert_eq!(come(false, 121), [false, false]);
        assert_eq!(come(true, 122), [false, false], "the wait began again");
        assert_eq!(come(true, 242), [true, true]);
        turn.asked = Some(at(242));
        let come = |seconds| [&SHORT, &ENOUGH].map(|pace| turn.has_come(pace, at(seconds)));
        assert_eq!(come(841), [false, false]);
        assert_eq!(come(842), [true, false]);
        assert_eq!(come(242 + 1800), [true, true]);
    }

    #[test]
    fn the_log_names_what_was_left_and_what_came_back() {
        let text = |short| line(host(8, 700), short, &json!({"freed_kb": 204_800}));
        let rest = "the computer has 700 of 8192 MiB left; 200 MiB given back";
        assert_eq!(text(true), format!("memory: is short, {rest}"));
        assert_eq!(text(false), format!("memory: idle device, {rest}"));
    }
}
