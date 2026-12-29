// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `vm.stats`: what the device's processes take of the computer.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use luz_control::protocol::types::vm::{CpuStats, MemoryStats, VmStatsResult};
use luz_control::protocol::{ErrorKind, ErrorObject};
use luz_control::server::MethodTable;
use luz_platform::usage;

use super::super::parts::Parts;
use super::super::power::processes;

/// Two clients that ask one after the other get the same figure instead of one taken over a moment.
const SHORTEST: Duration = Duration::from_millis(500);

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    let meter = Meter::starting(Instant::now());
    table.add_plain("vm.stats", move || stats(&device, &meter));
}

fn stats(parts: &Parts, meter: &Meter) -> Result<VmStatsResult, ErrorObject> {
    let Some(device) = parts.slot.get() else {
        let message = "the device has not started yet";
        return Err(ErrorObject::new(ErrorKind::VmState, message));
    };
    let used = usage::of_processes(&processes(parts))
        .map_err(|error| ErrorObject::new(ErrorKind::InternalError, error.to_string()))?;
    Ok(VmStatsResult {
        cpu: CpuStats {
            vcpus: u8::try_from(device.spec.cpus).unwrap_or(u8::MAX),
            usage_percent: meter.percent(used.processor, Instant::now()),
            exits_per_second: None,
        },
        memory: MemoryStats {
            guest_mib: device.spec.memory_mib,
            host_resident_mib: u32::try_from(used.resident_bytes >> 20).unwrap_or(u32::MAX),
            balloon_mib: None,
        },
        disk: None,
        net: None,
    })
}

struct Sample {
    at: Instant,
    processor: Duration,
    percent: f32,
}

/// The processor's use between two questions; the first answer is the average since the start.
struct Meter(Mutex<Sample>);

impl Meter {
    fn starting(at: Instant) -> Meter {
        Meter(Mutex::new(Sample {
            at,
            processor: Duration::ZERO,
            percent: 0.0,
        }))
    }

    /// Percent of one core, with the processor time of the device's processes so far.
    fn percent(&self, processor: Duration, now: Instant) -> f32 {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let passed = now - last.at;
        if passed >= SHORTEST {
            // Less than before when a process ended.
            let busy = processor.saturating_sub(last.processor);
            *last = Sample {
                at: now,
                processor,
                percent: 100.0 * busy.as_secs_f32() / passed.as_secs_f32(),
            };
        }
        last.percent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_use_is_that_since_the_last_question() {
        let start = Instant::now();
        let meter = Meter::starting(start);
        let ask = |busy_ms, at_ms| {
            let now = start + Duration::from_millis(at_ms);
            meter.percent(Duration::from_millis(busy_ms), now).round()
        };
        assert_eq!(ask(20_000, 10_000), 200.0, "since the start");
        assert_eq!(ask(20_500, 11_000), 50.0);
        assert_eq!(ask(20_900, 11_100), 50.0, "too soon after the last one");
        assert_eq!(ask(21_500, 12_000), 100.0);
        assert_eq!(ask(3_000, 13_000), 0.0, "a process ended");
    }
}
