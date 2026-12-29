// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device <name> screenshot <file.png>`: the newest frame of the device's ring (`docs/frames.md`), read here
//! and never sent through the service, written as a PNG (RGB, stored deflate blocks: no compression library).

use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use luz_frames::{Format, FrameReader};

const TRIES: usize = 20;

/// Saves the newest frame of the ring `name` to `path`; returns its size.
pub fn save(name: &str, path: &Path) -> Result<(u32, u32), String> {
    let mut reader = FrameReader::open(name).map_err(|e| format!("frame ring {name}: {e}"))?;
    let mut pixels = Vec::new();
    for _ in 0..TRIES {
        // Pixels from the slot, or the frame's shared GPU texture read back (lfr 1.1).
        if let Some(meta) = reader.newest()
            && let Some(stride) = reader.read_pixels(&meta, &mut pixels)
        {
            if !matches!(meta.format, Format::Xb24 | Format::Ab24) {
                return Err(format!("frame format {:?} is not RGBA", meta.format));
            }
            let png = encode(meta.width, meta.height, stride as usize, &pixels);
            fs::write(path, png).map_err(|e| format!("{}: {e}", path.display()))?;
            return Ok((meta.width, meta.height));
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("no complete frame in the ring (is the screen off?)".into())
}

/// A PNG of `height` rows of `stride` bytes of R, G, B, X pixels.
pub fn encode(width: u32, height: u32, stride: usize, pixels: &[u8]) -> Vec<u8> {
    let row = width as usize * 3;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        let line = &pixels[y * stride..y * stride + width as usize * 4];
        for pixel in line.as_chunks::<4>().0 {
            raw.extend_from_slice(&pixel[..3]);
        }
    }
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib_stored(&raw));
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// A zlib stream of stored (uncompressed) deflate blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
    for (index, block) in blocks.iter().enumerate() {
        out.push(u8::from(index + 1 == blocks.len()));
        let len = block.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
    }
    if blocks.is_empty() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn a_two_by_one_png() {
        let pixels = [255, 0, 0, 0, 0, 255, 0, 0];
        let png = encode(2, 1, 8, &pixels);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[png.len() - 12..], b"\0\0\0\0IEND\xaeB`\x82");
    }
}
