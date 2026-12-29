// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The thin layer between the protocols and the board's pipes: connecting, named threads, the log.

use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use luz_platform::pipe::{PipeReader, PipeStream, PipeWriter};

/// The caller's log: one line per call.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// A log that drops everything.
pub fn quiet() -> Log {
    Arc::new(|_| {})
}

/// How long a service waits for crosvm to create a channel's pipe.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(120);

/// Connects to a channel pipe crosvm serves and splits it for a reader and a writer.
pub fn connect(name: &str) -> io::Result<(PipeReader, PipeWriter)> {
    PipeStream::connect(name, CONNECT_TIMEOUT)?.split()
}

/// Starts a thread named after its service.
pub fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> io::Result<JoinHandle<()>> {
    thread::Builder::new().name(name.to_string()).spawn(body)
}
