// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One virtual processor of a partition: registers and the run loop step.

use windows_sys::Win32::System::Hypervisor::{
    WHV_PARTITION_HANDLE, WHV_REGISTER_NAME, WHV_REGISTER_VALUE, WHV_RUN_VP_EXIT_CONTEXT,
    WHvCreateVirtualProcessor, WHvDeleteVirtualProcessor, WHvGetVirtualProcessorRegisters,
    WHvRunVirtualProcessor, WHvRunVpExitReasonX64Halt, WHvRunVpExitReasonX64IoPortAccess,
    WHvSetVirtualProcessorRegisters, WHvX64RegisterCs, WHvX64RegisterRip,
};

use crate::error::WhpError;
use crate::partition::Partition;

/// Why the vCPU returned to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exit {
    Halt,
    /// Port I/O; the guest continues at `next_rip`.
    IoPort {
        next_rip: u64,
    },
    Other(i32),
}

/// A created vCPU. Declare it before its `Partition` in a struct so that it is dropped first.
pub(crate) struct Vcpu {
    partition: WHV_PARTITION_HANDLE,
    index: u32,
}

impl Vcpu {
    pub(crate) fn new(partition: &Partition, index: u32) -> Result<Self, WhpError> {
        // SAFETY: the partition handle is live and set up.
        let hresult = unsafe { WHvCreateVirtualProcessor(partition.handle(), index, 0) };
        WhpError::check("WHvCreateVirtualProcessor", hresult)?;
        Ok(Self {
            partition: partition.handle(),
            index,
        })
    }

    fn register(&self, name: WHV_REGISTER_NAME) -> Result<WHV_REGISTER_VALUE, WhpError> {
        let mut value = WHV_REGISTER_VALUE { Reg64: 0 };
        // SAFETY: one name and one value slot, both valid for the call.
        let hresult = unsafe {
            WHvGetVirtualProcessorRegisters(self.partition, self.index, &name, 1, &raw mut value)
        };
        WhpError::check("WHvGetVirtualProcessorRegisters", hresult)?;
        Ok(value)
    }

    fn set_register(
        &self,
        name: WHV_REGISTER_NAME,
        value: WHV_REGISTER_VALUE,
    ) -> Result<(), WhpError> {
        // SAFETY: one name and one value, both valid for the call.
        let hresult = unsafe {
            WHvSetVirtualProcessorRegisters(self.partition, self.index, &name, 1, &value)
        };
        WhpError::check("WHvSetVirtualProcessorRegisters", hresult)
    }

    /// Real mode: code segment at physical 0, execution from `rip`.
    pub(crate) fn enter_real_mode_at(&self, rip: u64) -> Result<(), WhpError> {
        let cs = self.register(WHvX64RegisterCs)?;
        // SAFETY: the value of WHvX64RegisterCs is a segment register.
        let mut segment = unsafe { cs.Segment };
        segment.Base = 0;
        segment.Selector = 0;
        self.set_register(WHvX64RegisterCs, WHV_REGISTER_VALUE { Segment: segment })?;
        self.set_rip(rip)
    }

    pub(crate) fn set_rip(&self, rip: u64) -> Result<(), WhpError> {
        self.set_register(WHvX64RegisterRip, WHV_REGISTER_VALUE { Reg64: rip })
    }

    /// Runs the vCPU until its next exit.
    pub(crate) fn run(&self) -> Result<Exit, WhpError> {
        let mut context = WHV_RUN_VP_EXIT_CONTEXT::default();
        // SAFETY: the context buffer is valid and of the size passed.
        let hresult = unsafe {
            WHvRunVirtualProcessor(
                self.partition,
                self.index,
                (&raw mut context).cast(),
                size_of::<WHV_RUN_VP_EXIT_CONTEXT>() as u32,
            )
        };
        WhpError::check("WHvRunVirtualProcessor", hresult)?;
        let reason = context.ExitReason;
        Ok(if reason == WHvRunVpExitReasonX64Halt {
            Exit::Halt
        } else if reason == WHvRunVpExitReasonX64IoPortAccess {
            let length = u64::from(context.VpContext._bitfield & 0x0F);
            Exit::IoPort {
                next_rip: context.VpContext.Rip + length,
            }
        } else {
            Exit::Other(reason)
        })
    }
}

impl Drop for Vcpu {
    fn drop(&mut self) {
        // SAFETY: the vCPU was created on this partition, which is still alive (drop order).
        unsafe { WHvDeleteVirtualProcessor(self.partition, self.index) };
    }
}
