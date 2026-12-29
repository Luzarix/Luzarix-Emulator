// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzarix-video/1` (`docs/video.md`): what the device's codec service and this computer say to each other. The other end is
//! `rom/packages/luzarix-video/src/link.h`.

use std::io::{self, Read, Write};

use luz_platform::media::decoder::{Codec, Colour, Picture};

const MAGIC: [u8; 4] = *b"LVID";
pub const VERSION: u16 = 1;
const GREETING: usize = 16;
const HEADER: usize = 24;
const PICTURE_HEADER: usize = 16;
/// No access unit of a video within the decoder's limits is longer.
pub const LONGEST_UNIT: usize = 16 << 20;
const LONGEST_REASON: usize = 512;
/// Flag of a unit: parameter sets without a picture.
const SETUP: u8 = 1;

/// How the device opens a decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Greeting {
    pub version: u16,
    /// 0 asks which formats there are.
    format: u16,
    /// `None`: a format this version does not know.
    pub codec: Option<Codec>,
    pub width: u32,
    pub height: u32,
}

impl Greeting {
    pub fn asks_for_formats(&self) -> bool {
        self.format == 0
    }
}

/// One message of the device. The bytes of a unit go into the caller's memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Unit { id: u64, setup: bool, time: i64 },
    Drain { id: u64 },
    Flush,
}

fn number<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(&bytes[at..at + N]);
    out
}

fn bad(text: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text.into())
}

pub fn read_greeting(from: &mut impl Read) -> io::Result<Greeting> {
    let mut bytes = [0; GREETING];
    from.read_exact(&mut bytes)?;
    if bytes[..4] != MAGIC {
        return Err(bad("not a greeting of luzarix-video"));
    }
    let format = u16::from_le_bytes(number(&bytes, 6));
    Ok(Greeting {
        version: u16::from_le_bytes(number(&bytes, 4)),
        format,
        codec: match format {
            1 => Some(Codec::Avc),
            2 => Some(Codec::Hevc),
            3 => Some(Codec::Vp9),
            4 => Some(Codec::Av1),
            _ => None,
        },
        width: u32::from_le_bytes(number(&bytes, 8)),
        height: u32::from_le_bytes(number(&bytes, 12)),
    })
}

/// Cuts a reason to what the protocol allows, between two characters.
fn short(reason: &str) -> &str {
    let mut end = reason.len().min(LONGEST_REASON);
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    &reason[..end]
}

/// The decoder is open, with a text for the device (the formats, when it asked for them), or why it is not.
pub fn answer(to: &mut impl Write, opened: Result<&str, &str>) -> io::Result<()> {
    let reason = short(opened.unwrap_or_else(|reason| reason));
    let mut bytes = Vec::with_capacity(GREETING + reason.len());
    bytes.extend(MAGIC);
    bytes.extend(VERSION.to_le_bytes());
    bytes.extend(u16::from(opened.is_err()).to_le_bytes());
    bytes.extend((reason.len() as u32).to_le_bytes());
    bytes.extend([0; 4]);
    bytes.extend(reason.as_bytes());
    to.write_all(&bytes)
}

/// The next message; the bytes of a unit replace what `unit` holds.
pub fn read(from: &mut impl Read, unit: &mut Vec<u8>) -> io::Result<Asked> {
    let mut header = [0; HEADER];
    from.read_exact(&mut header)?;
    let size = u32::from_le_bytes(number(&header, 4)) as usize;
    let id = u64::from_le_bytes(number(&header, 8));
    unit.clear();
    match (header[0], size) {
        (1, 0..=LONGEST_UNIT) => {
            unit.resize(size, 0);
            from.read_exact(unit)?;
            Ok(Asked::Unit {
                id,
                setup: header[1] & SETUP != 0,
                time: i64::from_le_bytes(number(&header, 16)),
            })
        }
        (2, 0) => Ok(Asked::Drain { id }),
        (3, 0) => Ok(Asked::Flush),
        (kind, size) => Err(bad(format!("a message {kind} of {size} bytes"))),
    }
}

fn header(kind: u8, size: usize, id: u64, time: i64) -> [u8; HEADER] {
    let mut bytes = [0; HEADER];
    bytes[0] = kind;
    bytes[4..8].copy_from_slice(&(size as u32).to_le_bytes());
    bytes[8..16].copy_from_slice(&id.to_le_bytes());
    bytes[16..].copy_from_slice(&time.to_le_bytes());
    bytes
}

/// The picture of unit `id`, shown at `time`.
pub fn picture(to: &mut impl Write, id: u64, time: i64, picture: &Picture) -> io::Result<()> {
    let mut front = [0; HEADER + PICTURE_HEADER];
    let size = PICTURE_HEADER + picture.nv12.len();
    front[..HEADER].copy_from_slice(&header(1, size, id, time));
    front[24..28].copy_from_slice(&picture.width.to_le_bytes());
    front[28..32].copy_from_slice(&picture.height.to_le_bytes());
    let Colour {
        range,
        primaries,
        transfer,
        matrix,
    } = picture.colour;
    front[32..36].copy_from_slice(&[range, primaries, transfer, matrix]);
    to.write_all(&front)?;
    to.write_all(&picture.nv12)
}

pub fn no_picture(to: &mut impl Write, id: u64) -> io::Result<()> {
    to.write_all(&header(2, 0, id, 0))
}

pub fn drained(to: &mut impl Write, id: u64) -> io::Result<()> {
    to.write_all(&header(3, 0, id, 0))
}

pub fn failed(to: &mut impl Write, reason: &str) -> io::Result<()> {
    let reason = short(reason);
    to.write_all(&header(4, reason.len(), 0, 0))?;
    to.write_all(reason.as_bytes())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_greeting_names_the_format_and_the_size() {
        let bytes = b"LVID\x01\0\x02\0\x80\x07\0\0\x38\x04\0\0";
        let greeting = read_greeting(&mut &bytes[..]).unwrap();
        assert_eq!((greeting.version, greeting.codec), (1, Some(Codec::Hevc)));
        assert_eq!((greeting.width, greeting.height), (1920, 1080));
        let unknown = read_greeting(&mut &b"LVID\x01\0\x09\0\0\0\0\0\0\0\0\0"[..]).unwrap();
        assert_eq!((unknown.codec, unknown.asks_for_formats()), (None, false));
        let asks = read_greeting(&mut &b"LVID\x01\0\0\0\0\0\0\0\0\0\0\0"[..]).unwrap();
        assert!(asks.asks_for_formats());
        assert!(read_greeting(&mut &b"GET / HTTP/1.1\r\n"[..]).is_err());
    }

    #[test]
    fn a_refusal_carries_its_reason() {
        let mut sent = Vec::new();
        answer(&mut sent, Ok("")).unwrap();
        assert_eq!(sent, b"LVID\x01\0\0\0\0\0\0\0\0\0\0\0");
        sent.clear();
        answer(&mut sent, Err("busy")).unwrap();
        assert_eq!(sent, b"LVID\x01\0\x01\0\x04\0\0\0\0\0\0\0busy");
        sent.clear();
        answer(&mut sent, Err(&"é".repeat(300))).unwrap();
        assert_eq!(sent.len(), GREETING + 512);
        answer(&mut Vec::new(), Err(&format!("a{}", "é".repeat(300)))).unwrap();
    }

    #[test]
    fn messages_of_the_device() {
        let mut bytes = Vec::new();
        bytes.extend(header(1, 3, 7, -5));
        bytes.extend(b"abc");
        bytes.extend(header(2, 0, 8, 0));
        bytes.extend(header(3, 0, 0, 0));
        bytes.extend(header(1, LONGEST_UNIT + 1, 9, 0));
        let mut from = &bytes[..];
        let mut unit = vec![9; 100];
        let first = read(&mut from, &mut unit).unwrap();
        let setup = false;
        assert_eq!(
            first,
            Asked::Unit {
                id: 7,
                setup,
                time: -5
            }
        );
        assert_eq!(unit, b"abc");
        assert_eq!(read(&mut from, &mut unit).unwrap(), Asked::Drain { id: 8 });
        assert_eq!(read(&mut from, &mut unit).unwrap(), Asked::Flush);
        assert!(read(&mut from, &mut unit).is_err());
    }

    #[test]
    fn a_picture_follows_its_size_and_colours() {
        let shown = Picture {
            time: 0,
            width: 4,
            height: 2,
            colour: Colour {
                range: 2,
                primaries: 1,
                transfer: 3,
                matrix: 1,
            },
            nv12: vec![7; 12],
        };
        let mut sent = Vec::new();
        picture(&mut sent, 5, 40_000, &shown).unwrap();
        assert_eq!(sent.len(), 24 + 16 + 12);
        assert_eq!((sent[0], sent[4], sent[8]), (1, 28, 5));
        assert_eq!(
            &sent[24..40],
            b"\x04\0\0\0\x02\0\0\0\x02\x01\x03\x01\0\0\0\0"
        );
        sent.clear();
        failed(&mut sent, "broken").unwrap();
        assert_eq!((sent[0], sent[4], &sent[24..]), (4, 6, &b"broken"[..]));
    }
}
