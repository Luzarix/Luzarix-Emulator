// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows: the times and working sets of processes, the memory status of the system.

use std::io;
use std::time::Duration;

use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;

use super::{HostMemory, ProcessUsage};
use crate::processes::{Process, checked, visit_tree};

pub(super) fn of_processes(roots: &[u32]) -> io::Result<ProcessUsage> {
    let mut usage = ProcessUsage::default();
    visit_tree(roots, |pid, born_after| {
        let Some(process) = Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)? else {
            return Ok(None);
        };
        let times = process.times()?;
        if times.created < born_after {
            return Ok(None);
        }
        usage.processor += Duration::from_nanos(times.busy.saturating_mul(100));
        usage.resident_bytes += resident(&process)?;
        Ok(Some(times.created))
    })?;
    Ok(usage)
}

fn resident(process: &Process) -> io::Result<u64> {
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size,
        ..Default::default()
    };
    // SAFETY: the handle is open with query access; the counters are writable and of the size given.
    checked(unsafe { K32GetProcessMemoryInfo(process.handle(), &mut counters, size) })?;
    Ok(counters.WorkingSetSize as u64)
}

pub(super) fn host_memory() -> io::Result<HostMemory> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: a writable structure with its size set.
    checked(unsafe { GlobalMemoryStatusEx(&mut status) })?;
    Ok(HostMemory {
        total_bytes: status.ullTotalPhys,
        available_bytes: status.ullAvailPhys,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn this_process_works_and_holds_memory() {
        let own = std::process::id();
        let before = of_processes(&[own]).unwrap();
        assert!(before.resident_bytes > 1 << 20, "{before:?}");
        let block = vec![1u8; 64 << 20];
        let start = std::time::Instant::now();
        let mut sum = 0u64;
        while start.elapsed() < Duration::from_millis(100) {
            sum += block
                .iter()
                .step_by(4096)
                .map(|b| u64::from(*b))
                .sum::<u64>();
        }
        assert!(sum > 0);
        let after = of_processes(&[own]).unwrap();
        assert!(after.processor > before.processor);
        assert!(
            after.resident_bytes >= before.resident_bytes + (48 << 20),
            "{after:?}"
        );
    }

    #[test]
    fn a_process_that_is_not_there_takes_nothing() {
        // Ids of Windows processes are multiples of four.
        assert_eq!(of_processes(&[3]).unwrap(), ProcessUsage::default());
    }

    #[test]
    fn the_host_has_some_of_its_memory_left() {
        let memory = host_memory().unwrap();
        assert!(memory.total_bytes > 1 << 30);
        assert!(memory.available_bytes > 0 && memory.available_bytes < memory.total_bytes);
    }
}
