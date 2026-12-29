// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Restarts after a failure (ADR 0021, 0046): a device that ended by a failure after its boot is started again by the
//! service, after a pause, at most `LIMIT` times in `WINDOW` for all causes together; a start, stop or kill by a client
//! drops a pending one. `recovery` in the configuration says which ends count.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::types::devices::{Restart, StopCause};
use luz_config::config::DeviceConfig;
use luz_library::ids::now_ms;

use crate::failed;
use crate::methods;
use crate::service::Service;

pub const LIMIT: u32 = 3;
pub const WINDOW: Duration = Duration::from_secs(30 * 60);
/// The pause before the 1st, 2nd and 3rd restart: the adapter is back, and the devices of one reset do not all
/// start in the same second.
const PAUSES: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(45),
];

#[derive(Default)]
struct DeviceRestarts {
    /// When the restarts of the window were planned, oldest first.
    planned: VecDeque<Instant>,
    /// Changes with every client action on the device; a pending restart only runs if it did not change.
    generation: u64,
}

#[derive(Default)]
pub struct Restarts {
    devices: Mutex<HashMap<String, DeviceRestarts>>,
}

impl Restarts {
    /// A client started, stopped or killed the device: a pending restart is dropped.
    pub fn cancel(&self, id: &str) {
        if let Ok(mut devices) = self.devices.lock() {
            devices.entry(id.into()).or_default().generation += 1;
        }
    }

    /// The next restart of the device at `now` and the generation it belongs to; `None` when the window is used up.
    pub fn plan(&self, id: &str, now: Instant) -> Option<(Restart, u64)> {
        let mut devices = self.devices.lock().ok()?;
        let device = devices.entry(id.into()).or_default();
        while device
            .planned
            .front()
            .is_some_and(|at| now.duration_since(*at) >= WINDOW)
        {
            device.planned.pop_front();
        }
        let done = device.planned.len();
        if done >= LIMIT as usize {
            return None;
        }
        device.planned.push_back(now);
        let pause = PAUSES[done.min(PAUSES.len() - 1)];
        let restart = Restart {
            attempt: done as u32 + 1,
            of: LIMIT,
            after_ms: pause.as_millis() as u64,
        };
        Some((restart, device.generation))
    }

    /// Whether no client acted on the device since `generation`.
    pub fn current(&self, id: &str, generation: u64) -> bool {
        self.devices
            .lock()
            .is_ok_and(|devices| devices.get(id).is_some_and(|d| d.generation == generation))
    }
}

/// What the supervisor reports when a device ended on its own for a known cause.
pub fn after_end(
    service: &Arc<Service>,
    id: &str,
    cause: StopCause,
    booted: bool,
    started_by: &str,
) {
    failed::keep(&service.dirs.device(id), now_ms());
    let Ok(record) = service.resolve(id) else {
        return;
    };
    if !booted || !wanted(&record.config, cause) {
        return;
    }
    let Some((restart, generation)) = service.restarts.plan(id, Instant::now()) else {
        return;
    };
    let (service, id, started_by) = (service.clone(), id.to_string(), started_by.to_string());
    let _ = thread::Builder::new()
        .name(format!("restart-{id}"))
        .spawn(move || {
            thread::sleep(Duration::from_millis(restart.after_ms));
            if !service.restarts.current(&id, generation)
                || service.supervisor.running().contains(&id)
                || service.shutdown_requested()
            {
                return;
            }
            // The configuration may have changed during the pause.
            let record = service.resolve(&id).ok();
            if let Some(record) = record.filter(|r| wanted(&r.config, cause)) {
                let _ = methods::restart(&service, &record, &started_by, restart);
            }
        });
}

/// A device stopped answering: with `recovery.when_frozen` it is ended, and its end is followed like a failure.
pub fn when_frozen(service: &Service, id: &str) {
    let frozen = service.resolve(id);
    if frozen.is_ok_and(|record| record.config.restarts_when_frozen()) {
        service.supervisor.end_unresponsive(id);
    }
}

/// Whether the configuration wants this end followed by a start.
fn wanted(config: &DeviceConfig, cause: StopCause) -> bool {
    match cause {
        StopCause::GpuLost | StopCause::VmFailed => config.restarts_after_failure(),
        StopCause::NotResponding => config.restarts_when_frozen(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_restarts_in_the_window_then_none_until_the_first_ages_out() {
        let restarts = Restarts::default();
        let start = Instant::now();
        let plans: Vec<_> = (0..4)
            .map(|minute| restarts.plan("a", start + Duration::from_secs(60 * minute)))
            .collect();
        let pauses: Vec<_> = plans
            .iter()
            .flatten()
            .map(|(r, _)| (r.attempt, r.after_ms))
            .collect();
        assert_eq!(pauses, [(1, 5_000), (2, 15_000), (3, 45_000)]);
        assert!(plans[3].is_none());
        let later = restarts.plan("a", start + WINDOW + Duration::from_secs(1));
        assert_eq!(later.map(|(r, _)| r.attempt), Some(3));
        assert_eq!(restarts.plan("b", start).map(|(r, _)| r.attempt), Some(1));
    }

    #[test]
    fn a_client_action_drops_the_pending_restart() {
        let restarts = Restarts::default();
        let (_, generation) = restarts.plan("a", Instant::now()).expect("plan");
        assert!(restarts.current("a", generation));
        restarts.cancel("a");
        assert!(!restarts.current("a", generation));
    }
}
