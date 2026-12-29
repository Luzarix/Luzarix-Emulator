// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows: overlapped named pipes. Each half owns an event and waits for its own operation, so a read
//! pending in one thread never holds a write of another.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    WaitNamedPipeW,
};

use super::overlapped::{Owned, closed_or, event, finish, last_error, overlapped_with};
use super::security::UserOnly;
pub(super) use super::security::current_user_sid;

const BUFFER_BYTES: u32 = 64 * 1024;

pub(super) fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

pub(super) struct Listener {
    name: Vec<u16>,
    security: UserOnly,
    next: Owned,
}

impl Listener {
    pub(super) fn bind(name: &str) -> io::Result<Listener> {
        let name = wide(name);
        let security = UserOnly::new()?;
        let next = instance(&name, &security, true).map_err(|error| {
            if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                io::Error::new(io::ErrorKind::AddrInUse, "another server owns the pipe")
            } else {
                error
            }
        })?;
        Ok(Listener {
            name,
            security,
            next,
        })
    }

    pub(super) fn accept(&mut self) -> io::Result<Stream> {
        while !self.client_came()? {}
        let fresh = instance(&self.name, &self.security, false)?;
        let pipe = std::mem::replace(&mut self.next, fresh);
        Ok(Stream::new(pipe, true))
    }

    /// Waits for a client. `false`: it closed its end before it was accepted. Windows then refuses every wait on this
    /// instance until it is disconnected, so without that nobody would ever be accepted again.
    fn client_came(&self) -> io::Result<bool> {
        let signal = event()?;
        let mut overlapped = overlapped_with(&signal);
        // SAFETY: `next` is a pipe instance we own; `overlapped` lives until `finish` returns.
        if unsafe { ConnectNamedPipe(self.next.0, &mut overlapped) } != 0 {
            return Ok(true);
        }
        match last_error() {
            ERROR_PIPE_CONNECTED => Ok(true),
            ERROR_IO_PENDING => finish(self.next.0, &overlapped).map(|_| true),
            ERROR_NO_DATA => {
                // SAFETY: `next` is a pipe instance we own.
                unsafe { DisconnectNamedPipe(self.next.0) };
                Ok(false)
            }
            _ => Err(io::Error::last_os_error()),
        }
    }
}

fn instance(name: &[u16], security: &UserOnly, first: bool) -> io::Result<Owned> {
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let attributes = security.attributes();
    // SAFETY: `name` is NUL-terminated UTF-16; `attributes` points at a descriptor alive in `security`.
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER_BYTES,
            BUFFER_BYTES,
            0,
            &attributes,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(Owned(handle))
}

/// What both halves of a connection share.
struct Shared {
    handle: Owned,
    server: bool,
    closed: AtomicBool,
}

pub(super) struct Stream {
    pipe: Arc<Shared>,
}

impl Stream {
    fn new(handle: Owned, server: bool) -> Stream {
        let closed = AtomicBool::new(false);
        let pipe = Arc::new(Shared {
            handle,
            server,
            closed,
        });
        Stream { pipe }
    }

    pub(super) fn connect(name: &str, timeout: Duration) -> io::Result<Stream> {
        let wide_name = wide(name);
        let deadline = Instant::now() + timeout;
        loop {
            // SAFETY: `wide_name` is NUL-terminated UTF-16; no security attributes, no template.
            let handle = unsafe {
                CreateFileW(
                    wide_name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                return Ok(Stream::new(Owned(handle), false));
            }
            let error = last_error();
            if Instant::now() >= deadline
                || !matches!(error, ERROR_FILE_NOT_FOUND | ERROR_PIPE_BUSY)
            {
                return Err(if error == ERROR_FILE_NOT_FOUND {
                    io::Error::new(io::ErrorKind::NotFound, format!("no server at {name}"))
                } else {
                    io::Error::from_raw_os_error(error as i32)
                });
            }
            if error == ERROR_PIPE_BUSY {
                // SAFETY: as above; waits at most 100 ms for a free instance.
                unsafe { WaitNamedPipeW(wide_name.as_ptr(), 100) };
            } else {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    pub(super) fn split(self) -> io::Result<(Half, Half)> {
        let reader = Half::new(self.pipe.clone())?;
        let writer = Half::new(self.pipe)?;
        Ok((reader, writer))
    }
}

pub(super) struct Half {
    pipe: Arc<Shared>,
    signal: Owned,
}

impl Half {
    fn new(pipe: Arc<Shared>) -> io::Result<Half> {
        let signal = event()?;
        Ok(Half { pipe, signal })
    }

    pub(super) fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(u32::MAX as usize) as u32;
        let mut overlapped = overlapped_with(&self.signal);
        // SAFETY: `buf` holds `len` bytes; `overlapped` lives until `finish` returns.
        let started = unsafe {
            ReadFile(
                self.pipe.handle.0,
                buf.as_mut_ptr(),
                len,
                ptr::null_mut(),
                &mut overlapped,
            )
        };
        self.complete(started != 0, &overlapped)
    }

    pub(super) fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let len = buf.len().min(u32::MAX as usize) as u32;
        let mut overlapped = overlapped_with(&self.signal);
        // SAFETY: `buf` holds `len` bytes; `overlapped` lives until `finish` returns.
        let started = unsafe {
            WriteFile(
                self.pipe.handle.0,
                buf.as_ptr(),
                len,
                ptr::null_mut(),
                &mut overlapped,
            )
        };
        match self.complete(started != 0, &overlapped)? {
            0 if !buf.is_empty() => Err(io::ErrorKind::BrokenPipe.into()),
            moved => Ok(moved),
        }
    }

    /// The result of an operation that `started` (or failed to start) with `overlapped`.
    fn complete(&self, started: bool, overlapped: &OVERLAPPED) -> io::Result<usize> {
        if !started && last_error() != ERROR_IO_PENDING {
            return closed_or(io::Error::last_os_error());
        }
        if self.pipe.closed.load(Ordering::SeqCst) {
            // It began after `close` had cancelled what was pending, and nobody else would end it.
            // SAFETY: cancels this operation alone; `overlapped` lives until `finish` returns.
            unsafe { CancelIoEx(self.pipe.handle.0, overlapped) };
        }
        match finish(self.pipe.handle.0, overlapped) {
            Ok(moved) => Ok(moved as usize),
            Err(error) => closed_or(error),
        }
    }

    pub(super) fn close(&self) {
        self.pipe.closed.store(true, Ordering::SeqCst);
        // SAFETY: cancels every operation pending on the pipe, from any thread; the handle stays valid.
        unsafe { CancelIoEx(self.pipe.handle.0, ptr::null()) };
        if self.pipe.server {
            // SAFETY: as above; ends the client's side of a server instance.
            unsafe { DisconnectNamedPipe(self.pipe.handle.0) };
        }
    }
}
