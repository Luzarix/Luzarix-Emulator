// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A thread that reads one of crosvm's pipes to its end: it connects while crosvm lives, and takes what the pipe still
//! holds after crosvm died (the last lines before a panic are there).

use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use luz_platform::log_file::LogFile;
use luz_platform::pipe::PipeStream;

/// How long one attempt to connect waits before it looks whether crosvm still lives.
const ATTEMPT: Duration = Duration::from_millis(100);
/// How long the pipes have to be read out once crosvm ended.
pub const DRAIN: Duration = Duration::from_secs(5);

pub struct PipeThread {
    gone: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl PipeThread {
    /// Connects to `pipe` (crosvm serves it) on a thread of its own and gives the connection to `body`.
    pub fn spawn(
        name: &str,
        pipe: String,
        body: impl FnOnce(PipeStream) + Send + 'static,
    ) -> PipeThread {
        let gone = Arc::new(AtomicBool::new(false));
        let ended = gone.clone();
        let thread = thread::Builder::new().name(name.into()).spawn(move || {
            if let Some(stream) = connect(&pipe, &ended) {
                body(stream);
            }
        });
        PipeThread {
            gone,
            thread: Mutex::new(thread.ok()),
        }
    }

    /// crosvm ended: waits until all its pipe held is read, at most until `deadline`.
    pub fn finish(&self, deadline: Instant) {
        self.gone.store(true, Ordering::SeqCst);
        let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        while thread.as_ref().is_some_and(|one| !one.is_finished()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        drop(thread.take());
    }
}

/// The connection to `pipe`; `None` once crosvm is gone without one, or where there are no pipes.
fn connect(pipe: &str, gone: &AtomicBool) -> Option<PipeStream> {
    loop {
        match PipeStream::connect(pipe, ATTEMPT) {
            Ok(stream) => return Some(stream),
            Err(error) if error.kind() == io::ErrorKind::Unsupported => return None,
            Err(_) if gone.load(Ordering::SeqCst) => return None,
            // Without a pipe yet the attempt has waited; the guest's first words need the reader at once.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => thread::sleep(ATTEMPT),
        }
    }
}

/// Reads `source` to its end into `log`, whether or not the disk takes it: the guest never waits for its log.
pub fn drain(source: &mut impl Read, log: &mut LogFile, mut seen: impl FnMut(&[u8])) {
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        match source.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => {
                log.write(&buffer[..count]);
                seen(&buffer[..count]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// Copies what crosvm writes to `pipe` into the bounded log at `path`.
pub fn copy_to_log(pipe: String, path: std::path::PathBuf) -> PipeThread {
    PipeThread::spawn("guest-log", pipe, move |stream| {
        // The writer half stays: closing it would end the connection.
        let Ok((mut reader, _writer)) = stream.split() else {
            return;
        };
        drain(&mut reader, &mut LogFile::new(path), |_| {});
    })
}

#[cfg(all(test, windows))]
mod tests {
    use std::fs;
    use std::io::Write;

    use luz_platform::pipe::PipeListener;

    use super::*;

    #[test]
    fn what_was_in_the_pipe_when_its_writer_died_is_read() {
        let id = std::process::id();
        let name = format!(r"\\.\pipe\luz-test-guest-log-{id}");
        let path = std::env::temp_dir().join(format!("luz-guest-log-{id}.log"));
        let _ = fs::remove_file(&path);
        let mut listener = PipeListener::bind(&name).unwrap();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let (pipe, file) = (name.clone(), path.clone());
        let copy = PipeThread::spawn("test", pipe, move |stream| {
            let (mut reader, _writer) = stream.split().unwrap();
            // Reads only once the writer is gone.
            wait.recv().unwrap();
            drain(&mut reader, &mut LogFile::new(file), |_| {});
        });
        let (_reader, mut writer) = listener.accept().unwrap().split().unwrap();
        writer
            .write_all(b"booting\nKernel panic - not syncing\n")
            .unwrap();
        drop((writer, _reader, listener));
        go.send(()).unwrap();
        copy.finish(Instant::now() + DRAIN);
        let log = fs::read_to_string(&path).unwrap();
        assert_eq!(log, "booting\nKernel panic - not syncing\n");
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_log_that_cannot_be_written_is_still_read_to_its_end() {
        // A folder where the log would be: no write succeeds.
        let folder = std::env::temp_dir();
        let text = vec![b'x'; 200 * 1024];
        let mut read = 0;
        let mut source = text.as_slice();
        drain(&mut source, &mut LogFile::new(folder), |data| {
            read += data.len()
        });
        assert_eq!(read, text.len());
    }

    #[test]
    fn a_pipe_that_never_came_does_not_keep_the_end_waiting() {
        let name = format!(r"\\.\pipe\luz-test-no-pipe-{}", std::process::id());
        let copy = PipeThread::spawn("test", name, |_| {});
        let started = Instant::now();
        copy.finish(started + DRAIN);
        assert!(started.elapsed() < DRAIN);
    }
}
