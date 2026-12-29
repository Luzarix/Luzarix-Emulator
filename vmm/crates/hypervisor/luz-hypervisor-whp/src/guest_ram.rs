// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Host memory that backs guest RAM: page-aligned, zeroed, released on drop.

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
};

use crate::error::WhpError;

/// A committed, zeroed host region of `len` bytes.
pub(crate) struct GuestRam {
    base: *mut u8,
    len: usize,
}

impl GuestRam {
    pub(crate) fn new(len: usize) -> Result<Self, WhpError> {
        // SAFETY: a fresh anonymous allocation; no existing memory is touched.
        let base = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                len,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        };
        if base.is_null() {
            // SAFETY: reads the calling thread's last error, no memory involved.
            let code = unsafe { GetLastError() } as i32;
            return Err(WhpError {
                call: "VirtualAlloc",
                code,
            });
        }
        Ok(Self {
            base: base.cast(),
            len,
        })
    }

    pub(crate) fn as_ptr(&self) -> *const u8 {
        self.base
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Copies `bytes` to `offset`; returns false when they do not fit.
    pub(crate) fn write(&mut self, offset: usize, bytes: &[u8]) -> bool {
        let Some(end) = offset.checked_add(bytes.len()) else {
            return false;
        };
        if end > self.len {
            return false;
        }
        // SAFETY: `offset..end` lies inside the committed region owned by `self`, and `bytes`
        // cannot overlap it (it is borrowed from elsewhere while `self` is borrowed mutably).
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.base.add(offset), bytes.len())
        };
        true
    }
}

impl Drop for GuestRam {
    fn drop(&mut self) {
        // SAFETY: `base` came from VirtualAlloc with MEM_RESERVE and is released exactly once.
        unsafe { VirtualFree(self.base.cast(), 0, MEM_RELEASE) };
    }
}
