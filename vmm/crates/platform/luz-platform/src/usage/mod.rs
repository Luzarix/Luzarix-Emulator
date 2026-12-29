// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What processes take of the host, and how much memory the host has left (LVMP `vm.stats`, ADR 0039).

use std::io;
use std::time::Duration;

/// Processor time and memory of several processes together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProcessUsage {
    /// Since their start; the part of a process that ended is gone.
    pub processor: Duration,
    /// In the host's memory now. A page two of the processes use counts in both.
    pub resident_bytes: u64,
}

/// The host's physical memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostMemory {
    pub total_bytes: u64,
    /// Free, or free at once: caches count.
    pub available_bytes: u64,
}

/// What the processes `roots` and everything they started take; one that ended takes nothing.
pub fn of_processes(roots: &[u32]) -> io::Result<ProcessUsage> {
    sys::of_processes(roots)
}

/// The host's memory now.
pub fn host_memory() -> io::Result<HostMemory> {
    sys::host_memory()
}

#[cfg(windows)]
#[path = "windows.rs"]
mod sys;

#[cfg(not(windows))]
mod sys {
    use super::{HostMemory, ProcessUsage, io};

    fn unsupported() -> io::Error {
        let message = "the use of the host is not read on this system";
        io::Error::new(io::ErrorKind::Unsupported, message)
    }

    pub(super) fn of_processes(_roots: &[u32]) -> io::Result<ProcessUsage> {
        Err(unsupported())
    }

    pub(super) fn host_memory() -> io::Result<HostMemory> {
        Err(unsupported())
    }
}
