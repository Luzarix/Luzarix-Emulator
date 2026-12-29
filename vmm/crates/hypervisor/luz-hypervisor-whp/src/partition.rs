// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A WHP partition: created, configured, set up; deleted on drop.

use windows_sys::Win32::System::Hypervisor::{
    WHV_PARTITION_HANDLE, WHvCreatePartition, WHvDeletePartition, WHvMapGpaRange,
    WHvMapGpaRangeFlagExecute, WHvMapGpaRangeFlagRead, WHvMapGpaRangeFlagWrite,
    WHvPartitionPropertyCodeProcessorCount, WHvSetPartitionProperty, WHvSetupPartition,
};

use crate::error::WhpError;
use crate::guest_ram::GuestRam;

/// An owned, set-up partition.
pub(crate) struct Partition {
    handle: WHV_PARTITION_HANDLE,
}

impl Partition {
    /// Creates a partition with `processors` vCPUs and sets it up.
    pub(crate) fn new(processors: u32) -> Result<Self, WhpError> {
        let mut handle: WHV_PARTITION_HANDLE = 0;
        // SAFETY: `handle` is a valid out pointer.
        WhpError::check("WHvCreatePartition", unsafe {
            WHvCreatePartition(&raw mut handle)
        })?;
        let partition = Self { handle };
        // SAFETY: the handle is live; the property buffer is a u32 of the size passed.
        let hresult = unsafe {
            WHvSetPartitionProperty(
                handle,
                WHvPartitionPropertyCodeProcessorCount,
                (&raw const processors).cast(),
                size_of::<u32>() as u32,
            )
        };
        WhpError::check("WHvSetPartitionProperty", hresult)?;
        // SAFETY: the handle is live and configured.
        WhpError::check("WHvSetupPartition", unsafe { WHvSetupPartition(handle) })?;
        Ok(partition)
    }

    pub(crate) fn handle(&self) -> WHV_PARTITION_HANDLE {
        self.handle
    }

    /// Maps `ram` read-write-execute at guest physical address `gpa`.
    /// The caller keeps `ram` alive longer than the partition.
    pub(crate) fn map(&self, ram: &GuestRam, gpa: u64) -> Result<(), WhpError> {
        let flags = WHvMapGpaRangeFlagRead | WHvMapGpaRangeFlagWrite | WHvMapGpaRangeFlagExecute;
        // SAFETY: `ram` is a committed, page-aligned region of `ram.len()` bytes; the caller keeps
        // it alive until the partition (and with it the mapping) is deleted.
        let hresult = unsafe {
            WHvMapGpaRange(
                self.handle,
                ram.as_ptr().cast(),
                gpa,
                ram.len() as u64,
                flags,
            )
        };
        WhpError::check("WHvMapGpaRange", hresult)
    }
}

impl Drop for Partition {
    fn drop(&mut self) {
        // SAFETY: the handle came from WHvCreatePartition and is deleted exactly once.
        unsafe { WHvDeletePartition(self.handle) };
    }
}
