// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The header and the samples on crosvm's sound pipes (its patch 0016) and the frames this crate works with: left and right,
//! -1 to 1.

/// Bytes of a header.
pub const HEADER: usize = 16;
const MAGIC: &[u8; 4] = b"LZS1";
/// More than any period of Android's audio.
const PAYLOAD_MAX: usize = 1 << 20;
const CHANNELS_MAX: u8 = 8;

pub type Frame = [f32; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sample {
    U8,
    S16,
    /// 24 bits in the lower part of 32.
    S24,
    S32,
}

impl Sample {
    pub fn bytes(self) -> usize {
        match self {
            Sample::U8 => 1,
            Sample::S16 => 2,
            Sample::S24 | Sample::S32 => 4,
        }
    }

    fn read(self, bytes: &[u8]) -> f32 {
        match (self, bytes) {
            (Sample::U8, [a, ..]) => (f32::from(*a) - 128.0) / 128.0,
            (Sample::S16, [a, b, ..]) => f32::from(i16::from_le_bytes([*a, *b])) / 32_768.0,
            (Sample::S24, [a, b, c, ..]) => {
                i32::from_le_bytes([0, *a, *b, *c]) as f32 / 2_147_483_648.0
            }
            (Sample::S32, [a, b, c, d, ..]) => {
                i32::from_le_bytes([*a, *b, *c, *d]) as f32 / 2_147_483_648.0
            }
            _ => 0.0,
        }
    }

    fn write(self, value: f32, out: &mut Vec<u8>) {
        let value = value.clamp(-1.0, 1.0);
        match self {
            Sample::U8 => out.push((value * 127.0 + 128.0) as u8),
            Sample::S16 => out.extend(((value * 32_767.0) as i16).to_le_bytes()),
            Sample::S24 => out.extend(((value * 8_388_607.0) as i32).to_le_bytes()),
            // `as` keeps the largest value of the type for what is over it.
            Sample::S32 => out.extend(((value * 2_147_483_648.0) as i32).to_le_bytes()),
        }
    }
}

/// The samples of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub sample: Sample,
    pub channels: u8,
    pub rate: u32,
}

impl Format {
    /// The format and the number of bytes that follow; `None` when the other side does not speak this protocol.
    pub fn read(header: &[u8; HEADER]) -> Option<(Format, usize)> {
        let number = |at: usize| {
            u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
        };
        let sample = match header[4] {
            0 => Sample::U8,
            1 => Sample::S16,
            2 => Sample::S24,
            3 => Sample::S32,
            _ => return None,
        };
        let format = Format {
            sample,
            channels: header[5],
            rate: number(8),
        };
        let payload = number(12) as usize;
        let known = header[..4] == *MAGIC
            && (1..=CHANNELS_MAX).contains(&format.channels)
            && (4_000..=192_000).contains(&format.rate)
            && payload <= PAYLOAD_MAX
            && payload.is_multiple_of(format.frame_bytes());
        known.then_some((format, payload))
    }

    pub fn frame_bytes(&self) -> usize {
        self.sample.bytes() * usize::from(self.channels)
    }

    /// Frames of `bytes`: one channel goes to both sides, more than two lose the others.
    pub fn frames(&self, bytes: &[u8]) -> Vec<Frame> {
        let size = self.sample.bytes();
        let frame = |bytes: &[u8]| {
            let left = self.sample.read(bytes);
            let right = bytes.get(size..).filter(|rest| !rest.is_empty());
            [left, right.map_or(left, |bytes| self.sample.read(bytes))]
        };
        bytes.chunks_exact(self.frame_bytes()).map(frame).collect()
    }

    /// The bytes of `frames`: one channel gets the middle of both sides, those after the second are silent.
    pub fn bytes(&self, frames: &[Frame]) -> Vec<u8> {
        let mut out = Vec::with_capacity(frames.len() * self.frame_bytes());
        for [left, right] in frames {
            if self.channels == 1 {
                self.sample.write((left + right) / 2.0, &mut out);
                continue;
            }
            for channel in 0..self.channels {
                let value = [left, right].get(usize::from(channel)).map_or(0.0, |v| **v);
                self.sample.write(value, &mut out);
            }
        }
        out
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A header as crosvm writes it.
    pub fn header(format: u8, channels: u8, rate: u32, payload: u32) -> [u8; HEADER] {
        let mut header = [0; HEADER];
        header[..4].copy_from_slice(MAGIC);
        (header[4], header[5]) = (format, channels);
        header[8..12].copy_from_slice(&rate.to_le_bytes());
        header[12..].copy_from_slice(&payload.to_le_bytes());
        header
    }

    #[test]
    fn a_header_is_checked() {
        let (format, payload) = Format::read(&header(1, 2, 48_000, 1920)).unwrap();
        assert_eq!((format.sample, format.channels), (Sample::S16, 2));
        assert_eq!((format.rate, payload), (48_000, 1920));
        for wrong in [
            header(9, 2, 48_000, 0),
            header(1, 0, 48_000, 0),
            header(1, 2, 0, 0),
            header(1, 2, 48_000, 3),
            header(1, 2, 48_000, u32::MAX - 3),
            [0; HEADER],
        ] {
            assert_eq!(Format::read(&wrong), None);
        }
    }

    #[test]
    fn samples_come_back_as_they_were() {
        let frames = [[0.0, 0.5], [-1.0, 1.0], [0.25, -0.25]];
        for sample in [Sample::U8, Sample::S16, Sample::S24, Sample::S32] {
            let format = Format {
                sample,
                channels: 2,
                rate: 48_000,
            };
            let bytes = format.bytes(&frames);
            assert_eq!(bytes.len(), 3 * format.frame_bytes());
            for (now, before) in format.frames(&bytes).iter().zip(&frames) {
                let far = (now[0] - before[0]).abs() + (now[1] - before[1]).abs();
                assert!(far < 0.02, "{sample:?}: {now:?} {before:?}");
            }
        }
    }

    #[test]
    fn one_channel_is_both_sides() {
        let mut format = Format {
            sample: Sample::S16,
            channels: 1,
            rate: 16_000,
        };
        let bytes = format.bytes(&[[0.5, 0.0]]);
        assert_eq!(bytes.len(), 2);
        let [left, right] = format.frames(&bytes)[0];
        assert!(left == right && (left - 0.25).abs() < 0.001);
        format.channels = 4;
        assert_eq!(format.bytes(&[[0.5, 0.5]])[4..], [0; 4]);
    }
}
