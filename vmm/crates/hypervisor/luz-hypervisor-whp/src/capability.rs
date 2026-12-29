// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! WHP capability queries.

use windows_sys::Win32::System::Hypervisor::{
    WHvCapabilityCodeHypervisorPresent, WHvGetCapability,
};
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::System::Threading::{IsProcessorFeaturePresent, PF_VIRT_FIRMWARE_ENABLED};
use windows_sys::core::{BOOL, w};

use crate::error::WhpError;

/// What keeps WHP from running a partition on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Obstacle {
    /// The processor's virtualization is switched off in the firmware.
    Firmware,
    /// Windows' optional feature is not installed.
    Feature,
    /// Everything is there, but the hypervisor does not run: Windows was not restarted since, or does not start it.
    Idle,
}

/// Whether Windows has the library of WHP: it comes with the optional feature. Programs that load it late
/// (`bins/delay_load.rs`) must not call WHP without it.
fn installed() -> bool {
    // SAFETY: a constant name; the library stays loaded for the life of the process.
    let library = unsafe {
        LoadLibraryExW(
            w!("winhvplatform.dll"),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    !library.is_null()
}

/// Whether WHP is there and reports a running hypervisor (`WHvCapabilityCodeHypervisorPresent`).
pub fn hypervisor_present() -> Result<bool, WhpError> {
    if !installed() {
        return Ok(false);
    }
    let mut present: BOOL = 0;
    let mut written = 0u32;
    // SAFETY: the buffer is a valid, writable BOOL of the size passed; `written` is a valid u32.
    let hresult = unsafe {
        WHvGetCapability(
            WHvCapabilityCodeHypervisorPresent,
            (&raw mut present).cast(),
            size_of::<BOOL>() as u32,
            &raw mut written,
        )
    };
    WhpError::check("WHvGetCapability", hresult)?;
    Ok(present != 0)
}

/// Why there is no hypervisor; `None` when one runs.
pub fn obstacle() -> Option<Obstacle> {
    if hypervisor_present().unwrap_or(false) {
        return None;
    }
    // SAFETY: a plain query. Under a running hypervisor it may say no; there is none here.
    let firmware = unsafe { IsProcessorFeaturePresent(PF_VIRT_FIRMWARE_ENABLED) } != 0;
    Some(match (firmware, installed()) {
        (false, _) => Obstacle::Firmware,
        (true, false) => Obstacle::Feature,
        (true, true) => Obstacle::Idle,
    })
}
