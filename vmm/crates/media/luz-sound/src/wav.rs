// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A WAV file as the microphone of a device: PCM of 8 to 32 bits or 32-bit float, any rate, any number of channels.

use std::fs;
use std::io;
use std::path::Path;

use crate::format::Frame;

/// Twenty minutes of a CD.
const SIZE_MAX: u64 = 200 * 1024 * 1024;
const PCM: u16 = 1;
const FLOAT: u16 = 3;
/// The real format is in the extension.
const EXTENSIBLE: u16 = 0xfffe;

#[derive(Debug)]
pub struct Wav {
    rate: u32,
    frames: Vec<Frame>,
}

fn refused(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text)
}

struct Layout {
    float: bool,
    channels: usize,
    rate: u32,
    bytes: usize,
}

impl Layout {
    fn read(chunk: &[u8]) -> io::Result<Layout> {
        let short = |at: usize| {
            let bytes = chunk.get(at..at + 2);
            bytes.map(|b| u16::from_le_bytes([b[0], b[1]]))
        };
        let (Some(mut tag), Some(channels), Some(bits)) = (short(0), short(2), short(14)) else {
            return Err(refused("the WAV file has no format"));
        };
        let rate = u32::from(short(4).unwrap_or(0)) | (u32::from(short(6).unwrap_or(0)) << 16);
        if tag == EXTENSIBLE {
            tag = short(24).unwrap_or(0);
        }
        let layout = Layout {
            float: tag == FLOAT,
            channels: usize::from(channels),
            rate,
            bytes: usize::from(bits / 8),
        };
        let known = (tag == PCM && [8, 16, 24, 32].contains(&bits)) || (tag == FLOAT && bits == 32);
        if !known || !(1..=32).contains(&channels) || !(4_000..=384_000).contains(&rate) {
            return Err(refused(
                "only WAV files with PCM of 8 to 32 bits or 32-bit float can be played",
            ));
        }
        Ok(layout)
    }

    fn sample(&self, bytes: &[u8]) -> f32 {
        match *bytes {
            [a] => (f32::from(a) - 128.0) / 128.0,
            [a, b] => f32::from(i16::from_le_bytes([a, b])) / 32_768.0,
            [a, b, c] => i32::from_le_bytes([0, a, b, c]) as f32 / 2_147_483_648.0,
            [a, b, c, d] if self.float => f32::from_le_bytes([a, b, c, d]).clamp(-1.0, 1.0),
            [a, b, c, d] => i32::from_le_bytes([a, b, c, d]) as f32 / 2_147_483_648.0,
            _ => 0.0,
        }
    }

    fn frames(&self, data: &[u8]) -> Vec<Frame> {
        let frame = |bytes: &[u8]| {
            let mut sides = bytes.chunks_exact(self.bytes).map(|b| self.sample(b));
            let left = sides.next().unwrap_or(0.0);
            [left, sides.next().unwrap_or(left)]
        };
        data.chunks_exact(self.bytes * self.channels)
            .map(frame)
            .collect()
    }
}

impl Wav {
    pub fn open(path: &Path) -> io::Result<Wav> {
        let meta = fs::metadata(path)?;
        if !meta.is_file() || meta.len() > SIZE_MAX {
            return Err(refused("a WAV file of at most 200 MB is expected"));
        }
        Self::parse(&fs::read(path)?)
    }

    fn parse(file: &[u8]) -> io::Result<Wav> {
        if file.get(..4) != Some(b"RIFF") || file.get(8..12) != Some(b"WAVE") {
            return Err(refused("this is no WAV file"));
        }
        let (mut at, mut layout) = (12, None);
        while let Some(head) = file.get(at..at + 8) {
            let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
            let start = at + 8;
            // A recorder that was cut off leaves a size beyond the end.
            let end = start.saturating_add(size).min(file.len());
            let chunk = &file[start..end];
            match (&head[..4], &layout) {
                (b"fmt ", _) => layout = Some(Layout::read(chunk)?),
                (b"data", Some(layout)) => {
                    let frames = layout.frames(chunk);
                    if frames.is_empty() {
                        break;
                    }
                    return Ok(Wav {
                        rate: layout.rate,
                        frames,
                    });
                }
                _ => {}
            }
            at = end + (size & 1);
        }
        Err(refused("the WAV file has no sound"))
    }

    /// The frame at `index` of a recording at `rate`; `None` after the end.
    pub fn frame(&self, index: u64, rate: u32, repeat: bool) -> Option<Frame> {
        let at = index as f64 * f64::from(self.rate) / f64::from(rate);
        let whole = at as usize;
        let place = if repeat {
            whole % self.frames.len()
        } else {
            whole
        };
        let a = self.frames.get(place)?;
        let b = self.frames.get(place + 1).unwrap_or(a);
        let part = (at - whole as f64) as f32;
        Some([a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part])
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A 16-bit file with one channel.
    pub fn file(rate: u32, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut out = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0\x01\0\x01\0".to_vec();
        out.extend(rate.to_le_bytes());
        out.extend((rate * 2).to_le_bytes());
        out.extend([2, 0, 16, 0]);
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn a_file_is_read_at_another_rate() {
        let wav = Wav::parse(&file(8_000, &[0, 16_384, 0, -16_384])).unwrap();
        let at = |index| wav.frame(index, 16_000, false);
        assert_eq!(at(0), Some([0.0; 2]));
        assert_eq!(at(1), Some([0.25; 2]), "between two samples");
        assert_eq!(at(2), Some([0.5; 2]));
        assert_eq!(at(8), None);
        assert_eq!(wav.frame(10, 16_000, true), Some([0.5; 2]));
    }

    #[test]
    fn what_is_no_sound_is_refused() {
        let good = file(8_000, &[1, 2]);
        let mut compressed = good.clone();
        compressed[32] = 2;
        for wrong in [&b"ID3"[..], &good[..20], &file(8_000, &[]), &compressed] {
            assert!(Wav::parse(wrong).is_err());
        }
        assert!(Wav::open(Path::new(".")).is_err());
        let mut cut = good.clone();
        let size = cut.len() - 8;
        cut[size..size + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Wav::parse(&cut).unwrap().frames.len(), 2);
    }
}
