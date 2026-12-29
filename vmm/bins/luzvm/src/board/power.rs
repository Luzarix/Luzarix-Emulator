// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The host processor's share of the device follows who uses it (ADR 0030), as the render rate does (ADR 0022).
//!
//! A device somebody watches, hears or works with, or whose app uses a camera or has a video open, runs as it was
//! started, and so does one that is being saved: its owner waits for that. An idle one gives way to the user's programs, and with the lowest mode `eco` it also runs at a low clock.
//! The share changes for crosvm's processes and `luz-net`, never for this runtime: the guest's HALs wait for its answers
//! on deadlines.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use luz_agent::Log;
use luz_agent::render::{PowerMode, RenderRate};
use luz_camera::Cameras;
use luz_control::protocol::types::vm::{VmPower, VmProcessor};
use luz_platform::priority::{HostShares, ProcessShares, ProcessorShare};
use luz_sound::Sound;

use super::parts::Parts;
use super::viewers::Viewers;

/// Android still works at its start by then (it is quiet after a median of 76 s, 108 s in 9 of 10 first boots).
const AFTER_BOOT: Duration = Duration::from_secs(120);
/// A lower share waits this long, so reopening a window does not flap it.
const DOWN_AFTER: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(500);
/// While the share is lowered: a window that opens gets the device back before its first new frame.
const POLL_LOWERED: Duration = Duration::from_millis(100);

/// The share of a device that is `in_use` or not, with `lowest` as the mode it may drop to.
fn share(in_use: bool, lowest: PowerMode) -> ProcessorShare {
    match lowest {
        _ if in_use => ProcessorShare::Usual,
        PowerMode::Performance => ProcessorShare::Usual,
        PowerMode::Balanced => ProcessorShare::Reduced,
        PowerMode::Eco => ProcessorShare::Economy,
    }
}

struct Given {
    share: ProcessorShare,
    lower_since: Option<Instant>,
}

/// The share given to the device's processes.
pub struct Processor {
    host: Box<dyn ProcessShares>,
    log: Log,
    given: Mutex<Given>,
    doubted: AtomicBool,
}

impl Processor {
    pub fn new(host: Box<dyn ProcessShares>, log: Log) -> Processor {
        Processor {
            host,
            log,
            given: Mutex::new(Given {
                share: ProcessorShare::Usual,
                lower_since: None,
            }),
            doubted: AtomicBool::new(false),
        }
    }

    fn given(&self) -> MutexGuard<'_, Given> {
        self.given.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn share(&self) -> ProcessorShare {
        self.given().share
    }

    /// The device may be frozen: with less than the usual share a busy computer lets it stand still for seconds, and
    /// nobody could tell the two apart (ADR 0046).
    pub fn doubt(&self, doubted: bool) {
        self.doubted.store(doubted, Ordering::Relaxed);
    }

    /// The share of a device that is `in_use` or not, with `lowest` as the mode it may drop to.
    fn wanted(&self, in_use: bool, lowest: PowerMode) -> ProcessorShare {
        share(in_use || self.doubted.load(Ordering::Relaxed), lowest)
    }

    /// Gives `target` to `processes`: more at once, less after 10 s in which it stayed less.
    fn step(&self, target: ProcessorShare, processes: &[u32], now: Instant) {
        let mut given = self.given();
        if target < given.share {
            let since = *given.lower_since.get_or_insert(now);
            if now - since < DOWN_AFTER {
                return;
            }
        }
        given.lower_since = None;
        if target == given.share {
            return;
        }
        let was = std::mem::replace(&mut given.share, target);
        drop(given);
        // A host that refuses (EcoQoS before Windows 10 1709) did what it could; asking again would not help.
        let refused = self.host.give(processes, target).err();
        let refused = refused.map_or_else(String::new, |error| format!("; {error}"));
        let (name, was) = (target.name(), was.name());
        (self.log)(&format!("processor share: {name} (was {was}){refused}"));
    }
}

/// `vm.status` `power`, and what follows who uses the device.
#[derive(Clone)]
pub struct Power {
    pub render: Arc<RenderRate>,
    pub processor: Arc<Processor>,
}

impl Power {
    pub fn new(render: Arc<RenderRate>, log: Log) -> Power {
        let host = Box::new(HostShares::default());
        Power {
            render,
            processor: Arc::new(Processor::new(host, log)),
        }
    }

    /// Nobody uses the device. One that is pinned to full performance never counts as idle.
    pub fn idle(&self) -> bool {
        self.processor.share() < ProcessorShare::Usual
    }

    pub fn status(&self) -> Option<VmPower> {
        let mut status = serde_json::to_value(self.render.status()).ok()?;
        let processor = match self.processor.share() {
            ProcessorShare::Usual => VmProcessor::Usual,
            ProcessorShare::Reduced => VmProcessor::Reduced,
            ProcessorShare::Economy => VmProcessor::Economy,
        };
        status["processor"] = serde_json::to_value(processor).ok()?;
        serde_json::from_value(status).ok()
    }
}

/// crosvm, `luz-net` and the process that decodes videos.
pub fn processes(parts: &Parts) -> Vec<u32> {
    let vm = parts.slot.get().map(|device| device.process.pid());
    let network = parts.stack.as_ref().and_then(|stack| stack.pid());
    let videos = parts.videos.as_ref().and_then(|videos| videos.pid());
    vm.into_iter().chain(network).chain(videos).collect()
}

fn in_use(parts: &Parts, viewers: &Viewers) -> bool {
    parts.sound.as_ref().is_some_and(Sound::heard)
        || parts.cameras.as_ref().is_some_and(Cameras::in_use)
        || parts.videos.as_ref().is_some_and(|videos| videos.in_use())
        || parts.slot.get().is_some_and(|device| device.stands_still())
        || parts.power.render.driven()
        || !viewers.pids().is_empty()
}

/// Follows who uses the device from two minutes after its boot until it stops; then it has the usual share again, to
/// shut down in time.
pub fn follow(parts: &Parts, viewers: &Viewers) {
    let (render, processor) = (&parts.power.render, &parts.power.processor);
    let mut wait = AFTER_BOOT;
    while !parts.stopping.wait(wait) {
        let target = processor.wanted(in_use(parts, viewers), render.lowest());
        processor.step(target, &processes(parts), Instant::now());
        let idle = parts.power.idle();
        parts.sensors.rest(idle);
        wait = if idle { POLL_LOWERED } else { POLL };
    }
    parts.sensors.rest(false);
    processor.step(ProcessorShare::Usual, &processes(parts), Instant::now());
}

#[cfg(test)]
mod tests {
    use std::io;

    use PowerMode::{Balanced, Eco, Performance};
    use ProcessorShare::{Economy, Reduced, Usual};

    use super::*;

    type Asked = Vec<(Vec<u32>, ProcessorShare)>;

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Asked>>);

    impl ProcessShares for Fake {
        fn give(&self, roots: &[u32], share: ProcessorShare) -> io::Result<()> {
            self.0.lock().unwrap().push((roots.to_vec(), share));
            Err(io::Error::other("no EcoQoS"))
        }
    }

    #[test]
    fn only_an_idle_device_gets_less_and_never_below_performance() {
        for lowest in [Eco, Balanced, Performance] {
            assert_eq!(share(true, lowest), Usual);
        }
        let idle = [Eco, Balanced, Performance].map(|lowest| share(false, lowest));
        assert_eq!(idle, [Economy, Reduced, Usual]);
    }

    #[test]
    fn a_device_that_may_be_frozen_has_the_usual_share() {
        let processor = Processor::new(Box::new(Fake::default()), Arc::new(|_| {}));
        assert_eq!(processor.wanted(false, Eco), Economy);
        processor.doubt(true);
        assert_eq!(processor.wanted(false, Eco), Usual);
        processor.doubt(false);
        assert_eq!(processor.wanted(false, Balanced), Reduced);
    }

    #[test]
    fn less_waits_10_s_and_more_comes_at_once() {
        let fake = Fake::default();
        let processor = Processor::new(Box::new(fake.clone()), Arc::new(|_| {}));
        let start = Instant::now();
        let step = |target, seconds: u64| {
            let now = start + Duration::from_secs(seconds);
            processor.step(target, &[7, 8], now);
            processor.share()
        };
        assert_eq!(step(Economy, 0), Usual);
        assert_eq!(step(Economy, 9), Usual);
        assert_eq!(step(Usual, 9), Usual);
        assert_eq!(step(Economy, 15), Usual, "the wait began again");
        assert_eq!(step(Economy, 25), Economy);
        assert_eq!(step(Economy, 99), Economy);
        assert_eq!(step(Usual, 99), Usual);
        // Refused or not, the host is asked once for each change.
        let asked = fake.0.lock().unwrap().clone();
        assert_eq!(asked, [(vec![7, 8], Economy), (vec![7, 8], Usual)]);
    }
}
