// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Reads any place of a disk image, also of one in Android's sparse format (AOSP `libsparse/sparse_format.h`), without
//! unpacking it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub const SPARSE_MAGIC: u32 = 0xED26_FF3A;
pub const RAW: u16 = 0xCAC1;
const FILL: u16 = 0xCAC2;
const CRC: u16 = 0xCAC4;
/// Our images have a few thousand.
const CHUNKS_MAX: u32 = 1 << 20;

#[derive(Debug, Clone, Copy)]
enum Content {
    /// The place in the file.
    Data(u64),
    Fill([u8; 4]),
    Nothing,
}

struct Chunk {
    start: u64,
    len: u64,
    content: Content,
}

/// An opened disk image.
pub struct RawImage {
    file: File,
    chunks: Vec<Chunk>,
}

pub fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub fn u16_at(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

pub fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from(u16_at(data, at)) | u32::from(u16_at(data, at + 2)) << 16
}

pub fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from(u32_at(data, at)) | u64::from(u32_at(data, at + 4)) << 32
}

impl RawImage {
    pub fn open(path: &Path) -> io::Result<RawImage> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut head = [0u8; 28];
        file.read_exact(&mut head)?;
        let chunks = if u32_at(&head, 0) == SPARSE_MAGIC {
            index(&mut file, &head, len)?
        } else {
            vec![Chunk {
                start: 0,
                len,
                content: Content::Data(0),
            }]
        };
        Ok(RawImage { file, chunks })
    }

    /// The size of the image unpacked.
    pub fn bytes(&self) -> u64 {
        self.chunks.last().map_or(0, |c| c.start + c.len)
    }

    /// Fills `out` from the place `at` of the image.
    pub fn read_at(&mut self, mut at: u64, mut out: &mut [u8]) -> io::Result<()> {
        while !out.is_empty() {
            let index = self.chunks.partition_point(|c| c.start + c.len <= at);
            let chunk = self.chunks.get(index).filter(|c| c.start <= at);
            let chunk = chunk.ok_or_else(|| invalid("a place behind the end of the image"))?;
            let inside = at - chunk.start;
            let n = usize::try_from(chunk.len - inside).unwrap_or(usize::MAX);
            let (now, rest) = out.split_at_mut(n.min(out.len()));
            match chunk.content {
                Content::Data(place) => {
                    self.file.seek(SeekFrom::Start(place + inside))?;
                    self.file.read_exact(now)?;
                }
                Content::Fill(pattern) => {
                    for (i, byte) in now.iter_mut().enumerate() {
                        *byte = pattern[(inside as usize + i) % 4];
                    }
                }
                Content::Nothing => now.fill(0),
            }
            at += now.len() as u64;
            out = rest;
        }
        Ok(())
    }
}

/// The chunks of a sparse image.
fn index(file: &mut File, head: &[u8], file_len: u64) -> io::Result<Vec<Chunk>> {
    let (header, chunk_header) = (u16_at(head, 8), u16_at(head, 10));
    let (block, count) = (u64::from(u32_at(head, 12)), u32_at(head, 20));
    if chunk_header < 12 || block == 0 || count > CHUNKS_MAX {
        return Err(invalid("a broken sparse image"));
    }
    let (mut place, mut start) = (u64::from(header), 0u64);
    let mut chunks = Vec::new();
    for _ in 0..count {
        let mut raw = [0u8; 16];
        file.seek(SeekFrom::Start(place))?;
        file.read_exact(&mut raw[..12])?;
        let (kind, total) = (u16_at(&raw, 0), u64::from(u32_at(&raw, 8)));
        let len = u64::from(u32_at(&raw, 4)) * block;
        let data = place + u64::from(chunk_header);
        if total < u64::from(chunk_header) {
            return Err(invalid("a broken chunk of a sparse image"));
        }
        let content = match kind {
            RAW if data.saturating_add(len) > file_len => {
                return Err(invalid("a sparse image that is cut short"));
            }
            RAW => Content::Data(data),
            FILL => {
                file.seek(SeekFrom::Start(data))?;
                file.read_exact(&mut raw[12..])?;
                Content::Fill([raw[12], raw[13], raw[14], raw[15]])
            }
            _ => Content::Nothing,
        };
        if kind != CRC && len > 0 {
            chunks.push(Chunk {
                start,
                len,
                content,
            });
            start = start
                .checked_add(len)
                .ok_or_else(|| invalid("a sparse image without an end"))?;
        }
        place += total;
    }
    Ok(chunks)
}
