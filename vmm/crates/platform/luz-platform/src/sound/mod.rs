// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The default speakers and the default microphone of the computer: 32-bit float samples, two channels, at the rate the
//! caller has (Windows converts). A stream runs on a thread of its own and ends when it is dropped, when its device
//! goes away or when another device becomes the default one; the caller opens it again.

#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
use wasapi as sys;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
use unsupported as sys;

/// Interleaved left and right samples in one buffer.
pub const CHANNELS: usize = 2;

/// Fills a buffer of the speakers.
pub type Fill = Box<dyn FnMut(&mut [f32]) + Send>;
/// Takes a buffer of the microphone.
pub type Take = Box<dyn FnMut(&[f32]) + Send>;

/// Plays on the default output.
pub struct Speaker(sys::Stream);

impl Speaker {
    /// Plays what `fill` writes, `rate` frames a second; `title` is what the volume mixer of the system shows.
    pub fn open(rate: u32, title: &str, fill: Fill) -> Result<Speaker, String> {
        sys::Stream::play(rate, title, fill).map(Speaker)
    }

    /// `false` once its device went away or is not the default one any more.
    pub fn works(&self) -> bool {
        self.0.runs()
    }
}

/// Records from the default input.
pub struct Microphone(sys::Stream);

impl Microphone {
    /// Hands what is recorded to `take`, `rate` frames a second.
    pub fn open(rate: u32, title: &str, take: Take) -> Result<Microphone, String> {
        sys::Stream::record(rate, title, take).map(Microphone)
    }

    /// `false` once its device went away or is not the default one any more.
    pub fn works(&self) -> bool {
        self.0.runs()
    }
}
