// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Media Foundation on this computer. Windows N has it only with Microsoft's "Media Feature Pack".

use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_LITE, MFShutdown, MFStartup};

use super::mft::error;
use crate::com::Com;
use crate::library::Library;

/// The programs load these when they are first used (`bins/delay_load.rs`): nothing may be called without them.
const LIBRARIES: [&str; 3] = ["mfplat.dll", "mf.dll", "mfreadwrite.dll"];

/// Refuses on a Windows without Media Foundation, in words for the user.
pub(crate) fn check() -> Result<(), String> {
    if LIBRARIES.iter().all(|name| Library::system(name).is_ok()) {
        return Ok(());
    }
    Err("this Windows has no media features: install the \"Media Feature Pack\" in its optional features".into())
}

/// COM and Media Foundation on this thread, for as long as the value lives. What uses it goes first.
pub(crate) struct Session {
    _com: Com,
}

impl Session {
    pub(crate) fn start() -> Result<Session, String> {
        check()?;
        let com = Com::start()?;
        // SAFETY: a plain call; paired with MFShutdown in Drop.
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.map_err(|e| error("MFStartup", e))?;
        Ok(Session { _com: com })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: pairs the successful MFStartup of this value.
        let _ = unsafe { MFShutdown() };
    }
}
