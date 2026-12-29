// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Video decoding by the host's graphics card (ADR 0041): access units in, NV12 pictures out. Windows: the decoders of
//! Media Foundation on a Direct3D 11 device. A format the card does not decode is refused; nothing falls back to the
//! processor here.

#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod pictures;
#[cfg(windows)]
mod transform;
#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use unsupported as sys;
#[cfg(windows)]
use windows as sys;

/// The largest pictures: 4K of cinemas, lying or standing.
pub const LONGEST_SIDE: u32 = 4096;
pub const MOST_PIXELS: u32 = 4096 * 2304;

/// The video formats of apps, eight bits a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Codec {
    Avc,
    Hevc,
    Vp9,
    Av1,
}

impl Codec {
    pub const ALL: [Codec; 4] = [Codec::Avc, Codec::Hevc, Codec::Vp9, Codec::Av1];

    /// The name in contracts and in the device's boot parameters.
    pub fn name(self) -> &'static str {
        match self {
            Codec::Avc => "avc",
            Codec::Hevc => "hevc",
            Codec::Vp9 => "vp9",
            Codec::Av1 => "av1",
        }
    }

    pub fn from_name(name: &str) -> Option<Codec> {
        Codec::ALL.into_iter().find(|codec| codec.name() == name)
    }

    /// Whether pictures can leave the decoder in another order than their access units went in.
    pub fn reorders(self) -> bool {
        matches!(self, Codec::Avc | Codec::Hevc)
    }
}

/// How the numbers of a picture are colours. The codes are Android's (`C2Color`), 0 where the stream does not say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Colour {
    pub range: u8,
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
}

/// One picture: `width * height` bytes of luma, then rows of U and V side by side at half the size, without padding.
/// The sides are even.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// The time given with its access unit.
    pub time: i64,
    pub width: u32,
    pub height: u32,
    pub colour: Colour,
    pub nv12: Vec<u8>,
}

/// The formats this computer's graphics card decodes; empty where it decodes none. Loads the card's driver.
pub fn hardware_codecs() -> Result<Vec<Codec>, String> {
    sys::hardware_codecs()
}

/// One stream being decoded. It stays on the thread that opened it.
pub struct VideoDecoder {
    inner: sys::Decoder,
}

impl VideoDecoder {
    /// `width` and `height` are what the app expects; the stream has the last word.
    pub fn open(codec: Codec, width: u32, height: u32) -> Result<VideoDecoder, String> {
        check_size(width, height)?;
        let inner = sys::Decoder::open(codec, width, height)?;
        Ok(VideoDecoder { inner })
    }

    /// Decodes one access unit shown at `time` (100 ns) and gives the pictures that are complete to `shown`, in the order
    /// they are shown.
    pub fn decode(
        &mut self,
        unit: &[u8],
        time: i64,
        shown: &mut dyn FnMut(Picture),
    ) -> Result<(), String> {
        self.inner.decode(unit, time, shown)
    }

    /// The end of the stream: every picture still inside comes out. A stream may follow.
    pub fn drain(&mut self, shown: &mut dyn FnMut(Picture)) -> Result<(), String> {
        self.inner.drain(shown)
    }

    /// Forgets what is inside, as after a jump to another place.
    pub fn flush(&mut self) -> Result<(), String> {
        self.inner.flush()
    }

    /// Takes the memory of a picture that is not needed any more, for the next one.
    pub fn reuse(&mut self, nv12: Vec<u8>) {
        self.inner.reuse(nv12);
    }
}

/// Refuses what no decoder is opened for.
fn check_size(width: u32, height: u32) -> Result<(), String> {
    let fits = width.max(height) <= LONGEST_SIDE && width.saturating_mul(height) <= MOST_PIXELS;
    if fits && width.min(height) >= 2 {
        return Ok(());
    }
    Err(format!(
        "pictures of {width}x{height} are not decoded (at most {LONGEST_SIDE} a side and {MOST_PIXELS} in all)"
    ))
}

#[cfg(all(test, windows))]
mod tests;
