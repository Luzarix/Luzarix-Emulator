// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows: priority classes and EcoQoS (`ProcessPowerThrottling`) of a process and everything it started.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io;
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetPriorityClass,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
};

use super::{ProcessShares, ProcessorShare};
use crate::processes::{Process, checked, visit_tree};

/// Raises this process to the above-normal priority class. Its children start at the normal class: Windows hands on
/// only the idle and below-normal ones.
pub fn raise_above_normal() -> io::Result<()> {
    // SAFETY: the pseudo handle of this process is always valid; the call takes no pointers.
    checked(unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) })
}

/// A process and the class it had at first.
struct Held {
    process: Process,
    usual_class: u32,
    created: u64,
}

impl Held {
    /// `None` for a process that ended.
    fn open(pid: u32) -> io::Result<Option<Held>> {
        let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION;
        let Some(process) = Process::open(pid, access)? else {
            return Ok(None);
        };
        // SAFETY: the handle is open with query access.
        let usual_class = unsafe { GetPriorityClass(process.handle()) };
        checked(usual_class as i32)?;
        let created = process.times()?.created;
        Ok(Some(Held {
            process,
            usual_class,
            created,
        }))
    }

    fn give(&self, share: ProcessorShare) -> io::Result<()> {
        let class = match share {
            ProcessorShare::Usual => self.usual_class,
            ProcessorShare::Reduced | ProcessorShare::Economy => BELOW_NORMAL_PRIORITY_CLASS,
        };
        let throttled = self.throttle(share == ProcessorShare::Economy);
        // SAFETY: the handle is open with set access.
        checked(unsafe { SetPriorityClass(self.process.handle(), class) }).and(throttled)
    }

    /// EcoQoS on, or back to the system's own choice.
    fn throttle(&self, on: bool) -> io::Result<()> {
        let speed = if on {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        } else {
            0
        };
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: speed,
            StateMask: speed,
        };
        // SAFETY: the handle is open with set access; the class takes this structure of this size.
        checked(unsafe {
            SetProcessInformation(
                self.process.handle(),
                ProcessPowerThrottling,
                (&raw const state).cast(),
                size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
        })
    }
}

/// The host's processes.
#[derive(Default)]
pub struct HostShares {
    held: Mutex<HashMap<u32, Held>>,
}

impl ProcessShares for HostShares {
    fn give(&self, roots: &[u32], share: ProcessorShare) -> io::Result<()> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.retain(|_, member| !member.process.ended());
        visit_tree(roots, |pid, born_after| {
            share_of(&mut held, pid, born_after, share)
        })
    }
}

/// Gives `share` to one process; its creation time, or `None` as [`visit_tree`] takes it.
fn share_of(
    held: &mut HashMap<u32, Held>,
    pid: u32,
    born_after: u64,
    share: ProcessorShare,
) -> io::Result<Option<u64>> {
    let member = match held.entry(pid) {
        Entry::Occupied(known) => known.into_mut(),
        Entry::Vacant(place) => match Held::open(pid)? {
            Some(member) if member.created >= born_after => place.insert(member),
            _ => return Ok(None),
        },
    };
    member.give(share)?;
    Ok(Some(member.created))
}

#[cfg(test)]
mod tests;
