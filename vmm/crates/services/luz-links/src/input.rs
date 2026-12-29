// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Host input through the board's virtio-input devices (ADR 0003): the guest sees a hardware touchscreen and
//! keyboard. LVMP `input.touch` events go out as given; `tap` / `swipe` / `text` add human timing (hold, small
//! jitter, eased paths, key-down / key-up gaps).
//! The touchscreen is in [`crate::touch`].
//! Event: u16 type, u16 code, i32 value (`virtio_input_event`, evdev codes), little-endian.

use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use luz_platform::pipe::{PipeListener, PipeReader, PipeWriter};

use crate::keys::{KEY_LEFTSHIFT, typed};
use crate::random::Random;

pub use crate::touch::{Contact, Touchscreen};

pub const EV_SYN: u16 = 0;
pub const EV_KEY: u16 = 1;
pub const EV_ABS: u16 = 3;
pub const BTN_TOUCH: u16 = 0x14A;
pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_MT_SLOT: u16 = 0x2F;
pub const ABS_MT_TOUCH_MAJOR: u16 = 0x30;
pub const ABS_MT_TOUCH_MINOR: u16 = 0x31;
pub const ABS_MT_X: u16 = 0x35;
pub const ABS_MT_Y: u16 = 0x36;
pub const ABS_MT_TRACKING_ID: u16 = 0x39;
pub const ABS_MT_PRESSURE: u16 = 0x3A;
/// crosvm patch 0004: the Luzarix touchscreen's pressure axis.
pub const PRESSURE_MAX: f64 = 255.0;

/// `(type, code, value)`.
pub type Event = (u16, u16, i32);
/// How the devices wait between events (`thread::sleep`; nothing in tests).
pub type Sleep = Box<dyn Fn(Duration) + Send + Sync>;

/// The bytes of `events` as virtio-input events.
pub fn encode(events: &[Event]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(events.len() * 8);
    for (kind, code, value) in events {
        bytes.extend_from_slice(&kind.to_le_bytes());
        bytes.extend_from_slice(&code.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// A served pipe end: the reader stays open with the writer.
struct Served {
    _reader: PipeReader,
    writer: PipeWriter,
}

impl Write for Served {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

type Sink = Arc<Mutex<Option<Box<dyn Write + Send>>>>;

/// The event source of one virtio-input device: a pipe crosvm connects to.
pub struct InputDevice {
    sink: Sink,
    sent: AtomicU64,
    failed: AtomicU64,
}

impl InputDevice {
    /// Creates the pipe `name` now and takes crosvm's connection on a thread of its own.
    pub fn serve(name: &str) -> io::Result<InputDevice> {
        let mut listener = PipeListener::bind(name)?;
        let sink: Sink = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&sink);
        thread::Builder::new()
            .name("input-accept".to_string())
            .spawn(move || {
                if let Ok((reader, writer)) = listener.accept().and_then(|stream| stream.split()) {
                    let served: Box<dyn Write + Send> = Box::new(Served {
                        _reader: reader,
                        writer,
                    });
                    *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(served);
                }
            })?;
        Ok(InputDevice::of(sink))
    }

    /// A device writing to `sink` (tests, other transports).
    pub fn with_sink(sink: Box<dyn Write + Send>) -> InputDevice {
        InputDevice::of(Arc::new(Mutex::new(Some(sink))))
    }

    fn of(sink: Sink) -> InputDevice {
        InputDevice {
            sink,
            sent: AtomicU64::new(0),
            failed: AtomicU64::new(0),
        }
    }

    /// Sends one batch; `false` before crosvm connected or when the write fails.
    pub fn send(&self, events: &[Event]) -> bool {
        let data = encode(events);
        let ok = match self
            .sink
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            Some(sink) => sink.write_all(&data).is_ok(),
            None => false,
        };
        let counter = if ok { &self.sent } else { &self.failed };
        counter.fetch_add(1, Ordering::Relaxed);
        ok
    }

    /// Batches sent (LVMP `dev.input_counters`).
    pub fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    /// Batches that could not be sent.
    pub fn failed(&self) -> u64 {
        self.failed.load(Ordering::Relaxed)
    }
}

pub(crate) fn sleep_seconds(sleep: &Sleep, seconds: f64) {
    sleep(Duration::from_secs_f64(seconds.max(0.0)));
}

/// The board's keyboard.
pub struct Keyboard {
    pub device: InputDevice,
    random: Random,
    sleep: Sleep,
}

impl Keyboard {
    pub fn new(device: InputDevice) -> Keyboard {
        Keyboard {
            device,
            random: Random::new(),
            sleep: Box::new(thread::sleep),
        }
    }

    /// Replaces the waits (tests).
    pub fn with_sleep(mut self, sleep: Sleep) -> Keyboard {
        self.sleep = sleep;
        self
    }

    pub fn down(&self, code: u16) -> bool {
        self.device.send(&[(EV_KEY, code, 1), (EV_SYN, 0, 0)])
    }

    pub fn up(&self, code: u16) -> bool {
        self.device.send(&[(EV_KEY, code, 0), (EV_SYN, 0, 0)])
    }

    /// Press and release with human timing (shift held around it when asked).
    pub fn key(&self, code: u16, shift: bool) {
        let wait = |low, high| sleep_seconds(&self.sleep, self.random.uniform(low, high));
        if shift {
            self.down(KEY_LEFTSHIFT);
            wait(0.02, 0.05);
        }
        self.down(code);
        wait(0.03, 0.08);
        self.up(code);
        if shift {
            wait(0.01, 0.03);
            self.up(KEY_LEFTSHIFT);
        }
        wait(0.04, 0.12);
    }

    /// Types `text` key by key; characters without a key ([`crate::untypeable`]) are skipped.
    pub fn type_text(&self, text: &str) {
        for (code, shift) in text.chars().filter_map(typed) {
            self.key(code, shift);
        }
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
pub(crate) mod tests;
