// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a device's camera can show (ADR 0038): the webcams of the computer, video files and still pictures, all as NV12.
//! Windows: Media Foundation and the Windows Imaging Component.

use std::path::Path;
use std::time::Duration;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as sys;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
use unsupported as sys;

/// A picture as NV12 without padding: a plane of brightness, then interleaved colour at half the resolution. Both sides
/// are even.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    nv12: Vec<u8>,
}

impl Picture {
    /// `None` when a side is odd or zero, or the bytes are not those of the size.
    pub fn new(width: usize, height: usize, nv12: Vec<u8>) -> Option<Picture> {
        let even = |side: usize| side > 0 && side.is_multiple_of(2);
        let fits = even(width) && even(height) && nv12.len() == width * height * 3 / 2;
        fits.then_some(Picture {
            width,
            height,
            nv12,
        })
    }

    /// A black one; the sides are rounded up to even ones.
    pub fn black(width: usize, height: usize) -> Picture {
        let even = |side: usize| side.max(1).next_multiple_of(2);
        let (width, height) = (even(width), even(height));
        let mut nv12 = vec![16; width * height * 3 / 2];
        nv12[width * height..].fill(128);
        Picture {
            width,
            height,
            nv12,
        }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The planes one after the other.
    pub fn nv12(&self) -> &[u8] {
        &self.nv12
    }

    /// The planes of brightness and of colour.
    pub fn planes(&self) -> (&[u8], &[u8]) {
        self.nv12.split_at(self.width * self.height)
    }

    pub fn planes_mut(&mut self) -> (&mut [u8], &mut [u8]) {
        self.nv12.split_at_mut(self.width * self.height)
    }
}

/// A webcam of the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Webcam {
    /// Stays the same while it is plugged into the same port.
    pub id: String,
    /// As the system shows it.
    pub name: String,
}

/// The webcams there are now. Opens none of them.
pub fn webcams() -> Result<Vec<Webcam>, String> {
    sys::webcams()
}

/// The picture in the file at `path`, as its camera was held, with no side longer than `longest`.
pub fn still(path: &Path, longest: u32) -> Result<Picture, String> {
    sys::still(path, longest)
}

/// Pictures one after another, from a webcam or a video file. It stays on the thread that opened it.
pub struct Footage(sys::Footage);

impl Footage {
    /// The webcam `id`, on until this value is dropped.
    pub fn webcam(id: &str, longest: u32) -> Result<Footage, String> {
        sys::Footage::webcam(id, longest).map(Footage)
    }

    /// A video file from its start.
    pub fn file(path: &Path, longest: u32) -> Result<Footage, String> {
        sys::Footage::file(path, longest).map(Footage)
    }

    /// The next picture and its time in the video; `None` at the end. Waits for a webcam to take it.
    pub fn read(&mut self) -> Result<Option<(Duration, Picture)>, String> {
        self.0.read()
    }

    /// A video file from its start again.
    pub fn rewind(&mut self) -> Result<(), String> {
        self.0.rewind()
    }
}

/// `width` × `height` scaled down until no side is longer than `longest`, with even sides.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "for the readers of a system")
)]
fn within(width: u32, height: u32, longest: u32) -> (u32, u32) {
    let (width, height) = (width.max(1), height.max(1));
    let larger = width.max(height);
    let scaled = |side: u32| {
        let side = if larger > longest {
            (u64::from(side) * u64::from(longest) / u64::from(larger)) as u32
        } else {
            side
        };
        (side & !1).max(2)
    };
    (scaled(width), scaled(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_the_bytes_of_its_size() {
        assert!(Picture::new(4, 2, vec![0; 12]).is_some());
        for (width, height, bytes) in [(4, 2, 11), (3, 2, 9), (0, 2, 0)] {
            assert!(
                Picture::new(width, height, vec![0; bytes]).is_none(),
                "{width}x{height}"
            );
        }
        let black = Picture::black(3, 1);
        assert_eq!((black.width(), black.height()), (4, 2));
        assert_eq!(black.planes(), (&[16; 8][..], &[128; 4][..]));
    }

    #[test]
    fn large_pictures_are_scaled_and_small_ones_are_not() {
        assert_eq!(within(1920, 1080, 1280), (1280, 720));
        assert_eq!(within(3000, 4000, 1280), (960, 1280));
        assert_eq!(within(641, 481, 1280), (640, 480));
        assert_eq!(within(20_000, 1, 1280), (1280, 2));
    }
}
