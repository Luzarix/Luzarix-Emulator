// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the graphics choice asks of the system: the devices, DXGI, one run of the functional check, the time.
//! [`SystemHost`] is the real one; tests give their own.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use luz_platform::dxgi::{self, VideoMemory};
use luz_platform::vulkan::{self, PhysicalDevice};

use crate::child;

/// How one run of the functional check's process ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChildEnd {
    /// It ended by itself: its exit code and what it printed.
    Ended {
        code: u32,
        stdout: String,
        stderr: String,
    },
    /// It did not end in [`child::TIMEOUT`] and was killed.
    TimedOut,
    /// It could not be started.
    NotStarted(String),
}

pub trait Host {
    /// Every Vulkan device, in the loader's order.
    fn devices(&self) -> Vec<PhysicalDevice>;
    /// The LUID of DXGI's high-performance adapter.
    fn preferred_luid(&self) -> Option<u64>;
    fn video_memory(&self, luid: u64) -> Option<VideoMemory>;
    /// Starts gfxstream on the device `gpu_index` in a process of its own.
    fn run_check(&self, backend: &Path, gpu_index: u32) -> ChildEnd;
    /// Unix time in milliseconds.
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
            })
    }
}

/// This host.
pub struct SystemHost {
    program: PathBuf,
}

impl SystemHost {
    /// `program` runs the check as `<program> gpu-probe <backend> <gpu index>` (`luzvm` itself).
    pub fn new(program: impl Into<PathBuf>) -> SystemHost {
        SystemHost {
            program: program.into(),
        }
    }
}

impl Host for SystemHost {
    fn devices(&self) -> Vec<PhysicalDevice> {
        vulkan::physical_devices()
    }

    fn preferred_luid(&self) -> Option<u64> {
        dxgi::preferred_luid()
    }

    fn video_memory(&self, luid: u64) -> Option<VideoMemory> {
        dxgi::video_memory(luid)
    }

    fn run_check(&self, backend: &Path, gpu_index: u32) -> ChildEnd {
        child::run(&self.program, backend, gpu_index)
    }
}
