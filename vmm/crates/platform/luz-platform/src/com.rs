// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! COM on a thread of ours.

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// COM on this thread, for as long as the value lives; it stays on the thread that made it.
pub(crate) struct Com(std::marker::PhantomData<*const ()>);

impl Com {
    pub(crate) fn start() -> Result<Com, String> {
        // SAFETY: a plain call; paired with CoUninitialize in Drop on the same thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|e| e.to_string())?;
        Ok(Com(std::marker::PhantomData))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: pairs the successful CoInitializeEx of this thread.
        unsafe { CoUninitialize() };
    }
}
