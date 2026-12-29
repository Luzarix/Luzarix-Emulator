// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Local endpoints between processes of one user: named pipes on Windows (the service API `lea/1`, ADR 0010).
//!
//! A connection splits into a reader and a writer that work at the same time from two threads (Windows:
//! overlapped I/O; a synchronous pipe would hold a write behind a pending read). The server end is open to the
//! current user only and to local clients only. Other hosts get `Unsupported` until phase C.

use std::io::{self, Read, Write};
use std::time::Duration;

mod names;
pub use names::open_names;
#[cfg(windows)]
mod overlapped;
#[cfg(windows)]
mod security;
#[cfg(windows)]
pub(crate) use security::UserOnly;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as sys;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
use unsupported as sys;

/// The server end of a named pipe: hands out one connection per client.
pub struct PipeListener {
    inner: sys::Listener,
}

impl PipeListener {
    /// Creates the first instance of `name` (`\\.\pipe\…`). Fails with `AddrInUse` when another server owns
    /// the name — how a second copy of a service learns that one already runs.
    pub fn bind(name: &str) -> io::Result<PipeListener> {
        Ok(PipeListener {
            inner: sys::Listener::bind(name)?,
        })
    }

    /// Waits for the next client.
    pub fn accept(&mut self) -> io::Result<PipeStream> {
        Ok(PipeStream {
            inner: self.inner.accept()?,
        })
    }
}

/// One connection, from either end.
pub struct PipeStream {
    inner: sys::Stream,
}

impl PipeStream {
    /// Connects to the server `name`, waiting up to `timeout` for it to appear or for a free instance.
    /// Fails with `NotFound` when no server appears in time.
    pub fn connect(name: &str, timeout: Duration) -> io::Result<PipeStream> {
        Ok(PipeStream {
            inner: sys::Stream::connect(name, timeout)?,
        })
    }

    /// The reading and the writing half, for two threads.
    pub fn split(self) -> io::Result<(PipeReader, PipeWriter)> {
        let (reader, writer) = self.inner.split()?;
        Ok((PipeReader { inner: reader }, PipeWriter { inner: writer }))
    }
}

/// Reads of a connection; `Ok(0)` when the other end closed it or [`PipeWriter::close`] ended it.
pub struct PipeReader {
    inner: sys::Half,
}

impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

/// Writes of a connection.
pub struct PipeWriter {
    inner: sys::Half,
}

impl PipeWriter {
    /// Ends the connection: a read pending in the other half returns `Ok(0)`.
    pub fn close(&self) {
        self.inner.close();
    }
}

impl Write for PipeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The current user's security identifier (`S-1-5-21-…`), which names per-user endpoints.
pub fn current_user_sid() -> io::Result<String> {
    sys::current_user_sid()
}
