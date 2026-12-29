// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The guest's serial console ttyS0: copied to `serial.log`, watched for the boot's
//! completion, and used for the runtime's root commands (power off). The console belongs to the runtime, never to
//! guest apps.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_platform::log_file::LogFile;
use luz_platform::pipe::{PipeStream, PipeWriter};

use crate::pipe_thread::{PipeThread, drain};

/// What init prints when Android reports the boot complete.
pub const BOOT_MARK: &[u8] = b"processing action (sys.boot_completed=1)";
pub const SERIAL_LOG: &str = "serial.log";
const CTRL_C: u8 = 0x03;
/// A line longer than this goes out in pieces with a pause between them.
const PIECE_BYTES: usize = 64;
const PIECE_PAUSE: Duration = Duration::from_millis(5);

/// Called with every piece of console output (the boot progress).
pub type OnOutput = Box<dyn Fn(&[u8]) + Send>;

/// The console of one device.
pub struct Console {
    mark: &'static [u8],
    started: Instant,
    booted: Mutex<Option<Duration>>,
    boot_signal: Condvar,
    writer: Mutex<Option<PipeWriter>>,
    pending: Mutex<Vec<Vec<u8>>>,
    /// How many pieces of output came.
    heard: Mutex<u64>,
    /// How many there were when the guest was asked and did not answer in time.
    asked: Mutex<Option<u64>>,
    output: Condvar,
    reading: OnceLock<PipeThread>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes in small pieces: the guest's serial port and shell do not take a long line at once.
fn paced(pipe: &mut impl Write, data: &[u8]) {
    for piece in data.chunks(PIECE_BYTES) {
        if pipe.write_all(piece).is_err() {
            return;
        }
        if data.len() > PIECE_BYTES {
            thread::sleep(PIECE_PAUSE);
        }
    }
}

impl Console {
    /// Connects to `pipe` (crosvm serves it) on a thread of its own and copies the output to `log`.
    pub fn start(pipe: String, log: PathBuf, on_output: Option<OnOutput>) -> Arc<Console> {
        Console::until(BOOT_MARK, pipe, log, on_output)
    }

    /// As `start`; Android counts as booted once `mark` came.
    pub fn until(
        mark: &'static [u8],
        pipe: String,
        log: PathBuf,
        on_output: Option<OnOutput>,
    ) -> Arc<Console> {
        let console = Arc::new(Console {
            mark,
            started: Instant::now(),
            booted: Mutex::new(None),
            boot_signal: Condvar::new(),
            writer: Mutex::new(None),
            pending: Mutex::new(Vec::new()),
            heard: Mutex::new(0),
            asked: Mutex::new(None),
            output: Condvar::new(),
            reading: OnceLock::new(),
        });
        let reader = console.clone();
        let reading = PipeThread::spawn("console", pipe, move |stream| {
            reader.run(stream, log, on_output);
        });
        let _ = console.reading.set(reading);
        console
    }

    /// crosvm ended: waits until what its console still held is in the log, at most until `deadline`.
    pub fn finish(&self, deadline: Instant) {
        if let Some(reading) = self.reading.get() {
            reading.finish(deadline);
        }
    }

    /// Sends one command line (ended by `\r`); queued until the console is connected.
    pub fn send(&self, line: &str) {
        let mut data = line.as_bytes().to_vec();
        data.push(b'\r');
        let mut writer = lock(&self.writer);
        match writer.as_mut() {
            Some(pipe) => paced(pipe, &data),
            None => lock(&self.pending).push(data),
        }
    }

    /// Whether the guest answers an empty line within `timeout`: its terminal echoes it, its shell writes a prompt. An image
    /// without a shell on the console never does. An answer that came too late for the question before counts for this
    /// one: a guest on a busy computer is slow, not silent.
    pub fn answers(&self, timeout: Duration) -> bool {
        let mut asked = lock(&self.asked);
        let before = asked.take().unwrap_or_else(|| *lock(&self.heard));
        if lock(&self.writer).is_none() {
            return false;
        }
        self.send("");
        let waited = self
            .output
            .wait_timeout_while(lock(&self.heard), timeout, |heard| *heard == before)
            .unwrap_or_else(PoisonError::into_inner);
        let silent = waited.1.timed_out();
        *asked = silent.then_some(before);
        !silent
    }

    /// Drops what the guest's shell has of an unfinished line (a long one can lose bytes on a busy host, and an open
    /// quote then takes every later command for text).
    pub fn clear_line(&self) {
        if let Some(pipe) = lock(&self.writer).as_mut() {
            let _ = pipe.write_all(&[CTRL_C]);
        }
    }

    /// The boot's length from the console's start, once Android reported it.
    pub fn boot_time(&self) -> Option<Duration> {
        *lock(&self.booted)
    }

    pub fn booted(&self) -> bool {
        self.boot_time().is_some()
    }

    /// Waits for the boot up to `timeout` (`None`: no limit); the boot's length when it came.
    pub fn wait_boot(&self, timeout: Option<Duration>) -> Option<Duration> {
        let deadline = timeout.map(|limit| Instant::now() + limit);
        let mut booted = lock(&self.booted);
        while booted.is_none() {
            let wait = match deadline {
                Some(deadline) => deadline.saturating_duration_since(Instant::now()),
                None => Duration::from_secs(3600),
            };
            if wait.is_zero() {
                return None;
            }
            booted = self
                .boot_signal
                .wait_timeout(booted, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *booted
    }

    fn run(&self, stream: PipeStream, log: PathBuf, on_output: Option<OnOutput>) {
        let Ok((mut reader, mut writer)) = stream.split() else {
            return;
        };
        {
            let mut slot = lock(&self.writer);
            for data in lock(&self.pending).drain(..) {
                paced(&mut writer, &data);
            }
            *slot = Some(writer);
        }
        let mut tail: Vec<u8> = Vec::new();
        drain(&mut reader, &mut LogFile::new(log), |data| {
            *lock(&self.heard) += 1;
            self.output.notify_all();
            self.check_boot(&mut tail, data);
            if let Some(callback) = &on_output {
                callback(data);
            }
        });
    }

    fn check_boot(&self, tail: &mut Vec<u8>, data: &[u8]) {
        tail.extend_from_slice(data);
        if !self.booted() && contains(tail, self.mark) {
            *lock(&self.booted) = Some(self.started.elapsed());
            self.boot_signal.notify_all();
        }
        let keep = tail.len().saturating_sub(self.mark.len());
        tail.drain(..keep);
    }
}

/// Whether `haystack` holds `needle`.
pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

#[cfg(test)]
#[path = "console_tests.rs"]
mod tests;
