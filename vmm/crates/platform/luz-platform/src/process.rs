// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Processes that outlive the one that starts them, without its handles.
//!
//! On Windows a child inherits every inheritable handle of its parent, not only the stdio it is given: a
//! service started from `luzctl … | cat` would keep the pipe of `cat` open for its whole life, and the device
//! runtimes the service starts would keep the service's console. Hence:
//! - [`spawn_detached`] starts a program with no handle of this process (no console, own process group), and outside of its
//!   job where the job allows that;
//! - [`private_std_handles`] makes this process's stdio handles non-inheritable, so the children it starts get
//!   only the stdio they are given.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

/// Starts `program` with `args`, detached: no console, no inherited handle, its own process group.
/// Returns its process id.
pub fn spawn_detached(program: &Path, args: &[&OsStr]) -> io::Result<u32> {
    sys::spawn_detached(program, args)
}

/// Starts `command` without a console window of its own.
pub fn without_window(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Makes this process's stdin, stdout and stderr handles non-inheritable (a no-op where children only get
/// what they are given).
pub fn private_std_handles() {
    sys::private_std_handles();
}

#[cfg(windows)]
mod sys {
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE_FLAG_INHERIT, SetHandleInformation};
    use windows_sys::Win32::System::Console::{
        GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CreateProcessW,
        DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
    };

    /// One argument quoted for the Windows command line (`CommandLineToArgvW` rules).
    fn quote(arg: &OsStr) -> Vec<u16> {
        let text: Vec<u16> = arg.encode_wide().collect();
        let plain = !text.is_empty()
            && !text
                .iter()
                .any(|&c| c == u16::from(b' ') || c == u16::from(b'\t') || c == u16::from(b'"'));
        if plain {
            return text;
        }
        let mut out = vec![u16::from(b'"')];
        let mut slashes = 0;
        for &c in &text {
            if c == u16::from(b'\\') {
                slashes += 1;
                continue;
            }
            let repeat = if c == u16::from(b'"') {
                slashes * 2 + 1
            } else {
                slashes
            };
            out.extend(std::iter::repeat_n(u16::from(b'\\'), repeat));
            slashes = 0;
            out.push(c);
        }
        out.extend(std::iter::repeat_n(u16::from(b'\\'), slashes * 2));
        out.push(u16::from(b'"'));
        out
    }

    pub(super) fn spawn_detached(program: &Path, args: &[&OsStr]) -> io::Result<u32> {
        let mut line = quote(program.as_os_str());
        for arg in args {
            line.push(u16::from(b' '));
            line.extend(quote(arg));
        }
        line.push(0);
        // SAFETY: STARTUPINFOW and PROCESS_INFORMATION are plain data; zero is their initial state.
        let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        // SAFETY: as above.
        let mut info: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        let mut create = |flags| {
            // SAFETY: `line` is a writable NUL-terminated UTF-16 command line; no handles are inherited.
            unsafe {
                CreateProcessW(
                    ptr::null(),
                    line.as_mut_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    flags,
                    ptr::null(),
                    ptr::null(),
                    &startup,
                    &mut info,
                )
            }
        };
        let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
        // A job that ends its processes would take the program along; not every job lets one go.
        if create(flags | CREATE_BREAKAWAY_FROM_JOB) == 0 && create(flags) == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both handles were returned by CreateProcessW and are closed once; the process runs on.
        unsafe {
            CloseHandle(info.hThread);
            CloseHandle(info.hProcess);
        }
        Ok(info.dwProcessId)
    }

    pub(super) fn private_std_handles() {
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: GetStdHandle returns this process's handle or null / invalid; clearing the inherit flag
            // of an invalid handle just fails.
            unsafe {
                let handle = GetStdHandle(which);
                if !handle.is_null() {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use std::ffi::OsStr;
    use std::io;
    use std::path::Path;
    use std::process::{Command, Stdio};

    pub(super) fn spawn_detached(program: &Path, args: &[&OsStr]) -> io::Result<u32> {
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(child.id())
    }

    pub(super) fn private_std_handles() {}
}
