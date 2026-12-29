// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows: overlapped operations and the handles they wait on, for the named pipes.

use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_OPERATION_ABORTED,
    ERROR_PIPE_NOT_CONNECTED, HANDLE,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::CreateEventW;

/// An owned kernel handle, closed once on drop.
pub(super) struct Owned(pub(super) HANDLE);

// SAFETY: a kernel handle may be used and closed from any thread.
unsafe impl Send for Owned {}
// SAFETY: as above; every operation on it carries its own OVERLAPPED.
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and owned by this value only.
        unsafe { CloseHandle(self.0) };
    }
}

pub(super) fn last_error() -> u32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32
}

/// A manual-reset event for one half's operations.
pub(super) fn event() -> io::Result<Owned> {
    // SAFETY: an unnamed manual-reset event with default security.
    let handle = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(Owned(handle))
}

/// Waits for an overlapped operation started on `pipe` with `overlapped`; returns the bytes moved.
pub(super) fn finish(pipe: HANDLE, overlapped: &OVERLAPPED) -> io::Result<u32> {
    let mut moved = 0u32;
    // SAFETY: `overlapped` was passed to the operation on `pipe` and stays alive until it completes here.
    if unsafe { GetOverlappedResult(pipe, overlapped, &mut moved, 1) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(moved)
}

pub(super) fn overlapped_with(event: &Owned) -> OVERLAPPED {
    // SAFETY: OVERLAPPED is plain data; all zero is its documented initial state.
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
    overlapped.hEvent = event.0;
    overlapped
}

/// `Ok(0)` for the errors that mean the connection ended, the error otherwise.
pub(super) fn closed_or(error: io::Error) -> io::Result<usize> {
    let code = error.raw_os_error().unwrap_or(0) as u32;
    if matches!(
        code,
        ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_OPERATION_ABORTED | ERROR_PIPE_NOT_CONNECTED
    ) {
        Ok(0)
    } else {
        Err(error)
    }
}
