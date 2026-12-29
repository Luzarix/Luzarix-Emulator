// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A byte link to the guest (a named pipe crosvm serves, or an in-memory pair in tests) and a line reader
//! with timeouts over it.

use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use luz_platform::lines::{Line, LineReader};
use luz_platform::pipe::{PipeStream, PipeWriter};

/// The longest answers are UI trees, a few megabytes. The guest is not trusted: it must not fill the host's memory.
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
/// Lines nobody has read yet; the guest waits when there are more.
const LINES_AHEAD: usize = 16;

/// Ends a link from any thread.
pub type Closer = Box<dyn Fn() + Send + Sync>;

/// One open connection: its reading and writing halves and a way to end it from any thread.
pub struct Link {
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    closer: Closer,
}

impl Link {
    /// A link of parts; `closer` must make a read pending in `reader` return `Ok(0)`.
    pub fn new(
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        closer: Closer,
    ) -> Link {
        Link {
            reader,
            writer,
            closer,
        }
    }

    /// Connects to the pipe server `name` (`\\.\pipe\…`), waiting up to `timeout` for it.
    pub fn pipe(name: &str, timeout: Duration) -> io::Result<Link> {
        let (reader, writer) = PipeStream::connect(name, timeout)?.split()?;
        let writer = Arc::new(Mutex::new(writer));
        let closing = Arc::clone(&writer);
        Ok(Link::new(
            Box::new(reader),
            Box::new(SharedWriter(writer)),
            Box::new(move || {
                closing
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .close()
            }),
        ))
    }

    /// The reader, the writer and the closer.
    pub fn into_parts(self) -> (Box<dyn Read + Send>, Box<dyn Write + Send>, Closer) {
        (self.reader, self.writer, self.closer)
    }
}

struct SharedWriter(Arc<Mutex<PipeWriter>>);

impl Write for SharedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Opens links to one guest endpoint; each call is a new connection.
pub trait Connector: Send + Sync {
    fn open(&self, timeout: Duration) -> io::Result<Link>;
}

/// Connections to a pipe crosvm serves.
pub struct PipeConnector {
    name: String,
}

impl PipeConnector {
    pub fn new(name: impl Into<String>) -> PipeConnector {
        PipeConnector { name: name.into() }
    }

    /// The pipe of a host-initiated vsock connection to guest `port` (crosvm patch 0003).
    pub fn vsock(pipe_prefix: &str, port: u32) -> PipeConnector {
        PipeConnector::new(format!(r"\\.\pipe\{pipe_prefix}\vsock-connect-{port}"))
    }
}

impl Connector for PipeConnector {
    fn open(&self, timeout: Duration) -> io::Result<Link> {
        Link::pipe(&self.name, timeout)
    }
}

/// Why no line came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineError {
    /// The other end is gone.
    Closed,
    /// No line in the time given.
    Timeout,
}

/// Lines of a reader, read on their own thread: trimmed, decoded as UTF-8 with replacement. A last line
/// without its newline is dropped, as the link ended in it.
pub(crate) struct Lines {
    lines: Receiver<String>,
}

impl Lines {
    pub(crate) fn spawn(reader: Box<dyn Read + Send>) -> Lines {
        let (sender, lines) = mpsc::sync_channel(LINES_AHEAD);
        // A thread that does not start drops the sender: the lines read as closed.
        let _ = thread::Builder::new()
            .name("agent-lines".to_string())
            .spawn(move || pump(reader, &sender));
        Lines { lines }
    }

    pub(crate) fn read(&self, timeout: Duration) -> Result<String, LineError> {
        self.lines
            .recv_timeout(timeout)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => LineError::Timeout,
                RecvTimeoutError::Disconnected => LineError::Closed,
            })
    }
}

fn pump(reader: Box<dyn Read + Send>, sender: &SyncSender<String>) {
    let mut reader = LineReader::new(reader, MAX_LINE_BYTES);
    // A longer line is no agent's: the session ends.
    while let Ok(Some(Line::Message(line))) = reader.next_line() {
        let text = String::from_utf8_lossy(&line).trim().to_string();
        if sender.send(text).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_without_an_end_ends_the_link() {
        let wait = Duration::from_secs(20);
        let endless = io::repeat(b'x').take(MAX_LINE_BYTES as u64 + 100_000);
        let lines = Lines::spawn(Box::new(io::Cursor::new(b"one\n").chain(endless)));
        assert_eq!(lines.read(wait), Ok("one".into()));
        assert_eq!(lines.read(wait), Err(LineError::Closed));
    }
}
