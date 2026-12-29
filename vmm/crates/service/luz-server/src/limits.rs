// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The computer's limits (ADR 0046): what a device of each profile gets here, how many run at once before the computer
//! gets slow, and the notice when more than that run. Calculated from what the system says and the table of costs.

use std::path::Path;
use std::time::Duration;

use luz_api::types::devices::{DeviceNotice, NoticeKind};
use luz_api::types::host::{Bound, GpuTier, HostGpu, HostLimits, ProfileLimit};
use luz_config::config::{CpuConfig, DeviceConfig, MemoryConfig};
use luz_config::profile::Profile;
use luz_platform::{disk, processor, usage};

use crate::limit_costs::*;
use crate::service::Service;

const MIB: u64 = 1 << 20;
const DISK_SAMPLE: u64 = 128 * MIB;
const DISK_TIME: Duration = Duration::from_secs(2);

/// What the calculation knows of the computer.
#[derive(Debug, Clone, Copy)]
pub struct Computer {
    pub memory_mib: u64,
    pub processors: u32,
    pub performance_processors: Option<u32>,
    /// Video memory, when a GPU renders the devices.
    pub video_mib: Option<u64>,
    /// Free on the disk of the data folder, when the system says it.
    pub disk_free_mib: Option<u64>,
}

impl Computer {
    /// The computer now; `None` when the system does not say its memory.
    pub fn read(data: &Path, gpu: Option<&HostGpu>) -> Option<Computer> {
        let memory = usage::host_memory().ok()?;
        let processors = processor::processors();
        let video = gpu.filter(|gpu| gpu.tier == GpuTier::Vulkan);
        Some(Computer {
            memory_mib: memory.total_bytes / MIB,
            processors: processors.logical,
            performance_processors: processors.performance,
            video_mib: video
                .and_then(|gpu| gpu.memory.as_ref())
                .map(|memory| memory.total_mb.into()),
            disk_free_mib: disk::free_bytes(data).ok().map(|free| free / MIB),
        })
    }

    /// The size of a new device of `profile`: the profile's own, less on a small computer.
    pub fn size(&self, profile: Profile) -> (u8, u32) {
        let own = profile.defaults();
        let cpus = if self.processors < SMALL_PROCESSORS {
            let half = (self.processors / 2).max(SMALL_DEVICE_CPUS);
            own.cpu_count.min(u8::try_from(half).unwrap_or(u8::MAX))
        } else {
            own.cpu_count
        };
        let memory = if self.memory_mib < SMALL_MEMORY_MIB {
            own.memory_mib.min(SMALL_DEVICE_MIB)
        } else {
            own.memory_mib
        };
        (cpus, memory)
    }

    /// Processor time devices may take, thousandths of a processor. A processor of a slower class counts half.
    fn processor_millis(&self) -> u64 {
        let logical = u64::from(self.processors);
        let millis = match self.performance_processors {
            Some(fast) => u64::from(fast) * 1000 + logical.saturating_sub(fast.into()) * 500,
            None => logical * 1000,
        };
        millis.saturating_sub(HOST_PROCESSORS_MILLIS)
    }

    fn busy_millis(&self) -> u64 {
        if self.video_mib.is_some() {
            BUSY_ON_GPU_MILLIS
        } else {
            BUSY_ON_PROCESSOR_MILLIS
        }
    }

    /// How many devices of `memory_mib` run at once, and what runs out first.
    fn fits(&self, memory_mib: u32) -> (u32, Bound) {
        let device = u64::from(memory_mib) + DEVICE_OVERHEAD_MIB;
        let video = self.video_mib.map(|total| {
            let free = total.saturating_sub(HOST_VIDEO_MIB);
            (free / DEVICE_VIDEO_MIB, Bound::GraphicsMemory)
        });
        let disk = self
            .disk_free_mib
            .map(|free| (free / DEVICE_DISK_MIB, Bound::Disk));
        let memory = self.memory_mib.saturating_sub(HOST_RESERVE_MIB) / device;
        let processor = self.processor_millis() / self.busy_millis();
        let (count, bound) = [video, disk]
            .into_iter()
            .flatten()
            .chain([(processor, Bound::Processor)])
            .fold((memory, Bound::Memory), |least, next| {
                if next.0 < least.0 { next } else { least }
            });
        (u32::try_from(count).unwrap_or(u32::MAX), bound)
    }

    pub fn limits(&self, disk_write_mib_s: Option<u32>) -> HostLimits {
        let profiles = Profile::ALL.map(|profile| {
            let (cpus, memory_mib) = self.size(profile);
            let (fits_at_once, bound_by) = self.fits(memory_mib);
            ProfileLimit {
                profile,
                cpus,
                memory_mib,
                fits_at_once,
                bound_by,
            }
        });
        HostLimits {
            memory_mib: self.memory_mib,
            processors: self.processors,
            performance_processors: self.performance_processors,
            data_free_mib: self.disk_free_mib.unwrap_or(0),
            disk_write_mib_s,
            profiles: profiles.to_vec(),
        }
    }

    /// What runs out first when devices of these sizes of guest memory run together; `None` while they all fit.
    fn over(&self, memory_mib: &[u32]) -> Option<Bound> {
        let devices = memory_mib.len() as u64;
        let memory: u64 = memory_mib
            .iter()
            .map(|size| u64::from(*size) + DEVICE_OVERHEAD_MIB)
            .sum();
        // One device alone is never "too many".
        if devices < 2 {
            None
        } else if memory > self.memory_mib.saturating_sub(HOST_RESERVE_MIB) {
            Some(Bound::Memory)
        } else if devices * self.busy_millis() > self.processor_millis() {
            Some(Bound::Processor)
        } else {
            let video = self.video_mib?.saturating_sub(HOST_VIDEO_MIB);
            (devices * DEVICE_VIDEO_MIB > video).then_some(Bound::GraphicsMemory)
        }
    }
}

/// Writes the size a new device gets into a configuration that leaves it out, when it is not the profile's own.
pub fn size_left_out(config: &mut DeviceConfig, computer: &Computer) {
    let own = config.profile.defaults();
    let (cpus, memory_mib) = computer.size(config.profile);
    if cpus != own.cpu_count && config.cpu.as_ref().is_none_or(|cpu| cpu.count.is_none()) {
        config.cpu.get_or_insert_with(CpuConfig::default).count = Some(cpus);
    }
    let left_out = config.memory.as_ref().is_none_or(|m| m.size_mib.is_none());
    if memory_mib != own.memory_mib && left_out {
        config
            .memory
            .get_or_insert_with(MemoryConfig::default)
            .size_mib = Some(memory_mib);
    }
}

/// The writing speed of the disk of `folder` in MiB/s, when it can be measured.
pub fn disk_speed(folder: &Path) -> Option<u32> {
    let speed = disk::write_speed(folder, DISK_SAMPLE, DISK_TIME).ok()?;
    u32::try_from(speed / MIB).ok()
}

/// The notice for the devices that run now, from the last `host.check`.
pub fn notice(service: &Service) -> Option<DeviceNotice> {
    let kept = service.host_check.lock().ok().and_then(|kept| kept.clone());
    let computer = Computer::read(&service.dirs.data, kept.as_ref().map(|k| &k.gpu))?;
    let running = service.supervisor.running();
    let sizes: Vec<u32> = service
        .records()
        .iter()
        .filter(|record| running.contains(&record.id))
        .map(|record| {
            let own = record.config.memory.as_ref().and_then(|m| m.size_mib);
            own.unwrap_or(record.config.profile.defaults().memory_mib)
        })
        .collect();
    let what = match computer.over(&sizes)? {
        Bound::Memory => "memory",
        Bound::Processor => "processors",
        Bound::GraphicsMemory => "video memory",
        Bound::Disk => "disk space",
    };
    Some(DeviceNotice {
        kind: NoticeKind::HostIsFull,
        // Without their number: a token for some devices learns nothing about the others (ADR 0044).
        message: format!(
            "this computer has not enough {what} for all the devices that run now: they may become slow"
        ),
    })
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
