// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The watch for a frozen device (ADR 0046): the health watcher's answers from the agent, and a second path when the agent
//! is silent: ADB's, or the console while another client holds ADB. A freeze becomes the health issue `not_responding`.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use luz_agent::PipeConnector;
use luz_agent::frozen::{Adb, EVERY, Freeze, Sample};
use luz_device::device::Device;
use luz_device::vm::ADB_GUEST_PORT;
use luz_links::adb::{Answer, probe};
use luz_platform::priority::ProcessorShare;

use super::parts::Parts;

/// Short enough that a probe never makes the loop look late.
const WAIT: Duration = Duration::from_secs(3);

/// Runs on its own thread from the boot until the device stops.
pub fn watch(parts: &Arc<Parts>, device: &Arc<Device>) {
    let adb = PipeConnector::vsock(&device.spec.pipe_prefix(), ADB_GUEST_PORT);
    let mut freeze = Freeze::default();
    let processor = &parts.power.processor;
    let started = Instant::now();
    let mut heard = 0;
    // Its silence counts only when it has answered in this run: not every image has a shell there.
    let mut console_talks = None;
    let mut second = SecondPath::default();
    while !parts.stopping.wait(EVERY) {
        let answers = parts.health.answers();
        let agent_answered = answers != heard;
        heard = answers;
        let now = started.elapsed();
        let lowered = processor.share() < ProcessorShare::Usual;
        // A runtime that can pause, save or restore a device says so here.
        // A device that is being saved stands still on purpose.
        let watched =
            device.process.running() && !device.stands_still() && !parts.health.agent_unasked();
        if watched && agent_answered && console_talks.is_none() {
            console_talks = Some(device.console.answers(WAIT));
        }
        let adb = (watched && freeze.wants_adb(now, agent_answered)).then(|| {
            // Both at once: one after the other would make the loop look late.
            let (adb, console) = thread::scope(|scope| {
                let console = scope.spawn(|| device.console.answers(WAIT));
                (probe(&adb, WAIT), console.join().unwrap_or(true))
            });
            second.judge(adb, (console_talks == Some(true)).then_some(console))
        });
        let sample = Sample {
            now,
            watched,
            agent_answered,
            adb,
            lowered,
        };
        if freeze.step(sample) {
            let reason = "the device answered nothing for 60 s";
            parts.health.raise("not_responding", "system", reason);
        }
        processor.doubt(freeze.doubted());
    }
}

/// What the second path has told since the boot.
#[derive(Default)]
struct SecondPath {
    /// ADB's service was not there when the guest answered last: silence on its path then says nothing.
    adb_is_off: bool,
}

impl SecondPath {
    /// ADB's word; without one the console's, if it has any (`None`: it never talked).
    fn judge(&mut self, adb: Answer, console: Option<bool>) -> Adb {
        match adb {
            Answer::Answered => self.adb_is_off = false,
            Answer::Closed => self.adb_is_off = true,
            Answer::Silent if !self.adb_is_off => return Adb::Silent,
            Answer::Silent | Answer::Taken => {
                return match console {
                    Some(true) => Adb::Answered,
                    Some(false) => Adb::Silent,
                    None => Adb::Unknown,
                };
            }
        }
        Adb::Answered
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_speaks_only_where_adb_cannot_be_asked() {
        let mut path = SecondPath::default();
        assert_eq!(path.judge(Answer::Silent, Some(true)), Adb::Silent);
        assert_eq!(path.judge(Answer::Answered, Some(false)), Adb::Answered);
        assert_eq!(path.judge(Answer::Taken, Some(true)), Adb::Answered);
        assert_eq!(path.judge(Answer::Taken, Some(false)), Adb::Silent);
        assert_eq!(path.judge(Answer::Taken, None), Adb::Unknown);
    }

    #[test]
    fn a_guest_without_adb_is_asked_over_the_console() {
        let mut path = SecondPath::default();
        assert_eq!(path.judge(Answer::Closed, Some(false)), Adb::Answered);
        assert_eq!(path.judge(Answer::Silent, Some(true)), Adb::Answered);
        assert_eq!(path.judge(Answer::Silent, Some(false)), Adb::Silent);
        assert_eq!(path.judge(Answer::Silent, None), Adb::Unknown);
        assert_eq!(path.judge(Answer::Answered, None), Adb::Answered);
        assert_eq!(path.judge(Answer::Silent, Some(true)), Adb::Silent);
    }
}
