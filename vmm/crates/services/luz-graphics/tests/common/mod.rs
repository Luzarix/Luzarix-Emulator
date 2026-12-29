// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A scripted host and a runtime folder for the tests of the graphics choice.

#![allow(dead_code)] // Each test program uses a part of this.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use luz_graphics::{BACKEND, ChildEnd, Device, Gpu, Host, Mode, PhysicalDevice, VideoMemory};

pub const API_1_4: u32 = (1 << 22) | (4 << 12) | 341;
/// `VkPhysicalDeviceType`.
pub const INTEGRATED: u32 = 1;
pub const DISCRETE: u32 = 2;
pub const CPU: u32 = 4;

pub fn card(name: &str, device_type: u32, luid: Option<u64>) -> PhysicalDevice {
    PhysicalDevice {
        name: name.to_string(),
        api_version: API_1_4,
        driver_version: (610 << 22) | (88 << 14),
        vendor_id: 0x10DE,
        device_id: 0x2184,
        device_type,
        luid,
        driver_id: 4,
        driver_info: String::new(),
        extensions: Vec::new(),
    }
}

pub fn geforce() -> PhysicalDevice {
    card("GeForce", DISCRETE, Some(0x100))
}

pub fn gpu() -> Gpu {
    Gpu::from_device(0, &geforce())
}

pub fn ended(code: u32, stdout: &str, stderr: &str) -> ChildEnd {
    ChildEnd::Ended {
        code,
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    }
}

pub struct FakeHost {
    pub devices: Vec<PhysicalDevice>,
    pub preferred: Option<u64>,
    pub end: RefCell<ChildEnd>,
    pub available_mb: u64,
    pub now: Cell<i64>,
    pub runs: RefCell<Vec<u32>>,
}

impl FakeHost {
    pub fn of(devices: Vec<PhysicalDevice>) -> FakeHost {
        FakeHost {
            devices,
            preferred: None,
            end: RefCell::new(ended(0, "start\nok\n", "")),
            available_mb: 5000,
            now: Cell::new(1_000_000_000),
            runs: RefCell::new(Vec::new()),
        }
    }

    pub fn failing(devices: Vec<PhysicalDevice>, error: &str) -> FakeHost {
        let host = FakeHost::of(devices);
        *host.end.borrow_mut() = ended(1, "start\n", error);
        host
    }
}

impl Host for FakeHost {
    fn devices(&self) -> Vec<PhysicalDevice> {
        self.devices.clone()
    }

    fn preferred_luid(&self) -> Option<u64> {
        self.preferred
    }

    fn video_memory(&self, _luid: u64) -> Option<VideoMemory> {
        Some(VideoMemory {
            total_mb: 6144,
            available_mb: Some(self.available_mb),
        })
    }

    fn run_check(&self, _backend: &Path, gpu_index: u32) -> ChildEnd {
        self.runs.borrow_mut().push(gpu_index);
        self.end.borrow().clone()
    }

    fn now_ms(&self) -> i64 {
        self.now.get()
    }
}

/// An empty folder of its own, removed when dropped.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::SeqCst);
        let name = format!("luz-graphics-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        // Left over by a run that was killed, if anything.
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("test folder");
        Folder(path)
    }

    /// The device of a runtime in this folder, with a backend.
    pub fn device(&self, requested: Mode) -> Device {
        let backend = self.0.join(BACKEND);
        fs::write(&backend, b"dll").expect("test backend");
        Device {
            requested,
            backend,
            cache: self.0.join("cache"),
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
