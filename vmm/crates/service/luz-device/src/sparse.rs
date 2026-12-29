// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Android sparse images (`simg2img`), expanded into an open disk file without loading them whole, as
//! `rom/pipeline/luzrom/sparse.py` (format: AOSP `system/core/libsparse/sparse_format.h`).

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

const MAGIC: u32 = 0xED26_FF3A;
const FILE_HEADER_BYTES: usize = 28;
const CHUNK_HEADER_BYTES: u64 = 12;
const CHUNK_RAW: u16 = 0xCAC1;
const CHUNK_FILL: u16 = 0xCAC2;
const CHUNK_DONT_CARE: u16 = 0xCAC3;
const CHUNK_CRC32: u16 = 0xCAC4;
const COPY_STEP: usize = 16 * 1024 * 1024;

struct Header {
    header_bytes: u64,
    chunk_header_bytes: u64,
    block: u64,
    blocks: u64,
    chunks: u32,
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn le16(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn le32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// Whether `path` starts with the sparse magic.
pub fn is_sparse(path: &Path) -> io::Result<bool> {
    let mut head = [0u8; 4];
    let mut file = File::open(path)?;
    Ok(file.read_exact(&mut head).is_ok() && u32::from_le_bytes(head) == MAGIC)
}

fn header(source: &mut impl Read, path: &Path) -> io::Result<Header> {
    let mut data = [0u8; FILE_HEADER_BYTES];
    source.read_exact(&mut data)?;
    if le32(&data, 0) != MAGIC {
        return Err(invalid(format!("{} is not a sparse image", path.display())));
    }
    Ok(Header {
        header_bytes: u64::from(le16(&data, 8)),
        chunk_header_bytes: u64::from(le16(&data, 10)),
        block: u64::from(le32(&data, 12)),
        blocks: u64::from(le32(&data, 16)),
        chunks: le32(&data, 20),
    })
}

/// Size of the raw image that `path` expands to.
pub fn raw_size(path: &Path) -> io::Result<u64> {
    let header = header(&mut File::open(path)?, path)?;
    Ok(header.block * header.blocks)
}

/// Expands `path` into `disk` at `offset`; holes and zero fills are skipped with a seek, so a sparse target stays
/// sparse. Returns the raw size.
pub fn unsparse_into<D: Write + Seek>(path: &Path, disk: &mut D, offset: u64) -> io::Result<u64> {
    let mut source = BufReader::new(File::open(path)?);
    let head = header(&mut source, path)?;
    source.seek(SeekFrom::Start(head.header_bytes))?;
    disk.seek(SeekFrom::Start(offset))?;
    for _ in 0..head.chunks {
        let mut chunk = [0u8; CHUNK_HEADER_BYTES as usize];
        source.read_exact(&mut chunk)?;
        let (kind, count, total) = (le16(&chunk, 0), le32(&chunk, 4), le32(&chunk, 8));
        source.seek_relative(head.chunk_header_bytes as i64 - CHUNK_HEADER_BYTES as i64)?;
        let size = u64::from(count) * head.block;
        match kind {
            CHUNK_RAW => copy(&mut source, disk, size)?,
            CHUNK_FILL => {
                let mut pattern = [0u8; 4];
                source.read_exact(&mut pattern)?;
                if pattern == [0; 4] {
                    disk.seek(SeekFrom::Current(size as i64))?;
                } else {
                    fill(disk, pattern, size)?;
                }
            }
            CHUNK_DONT_CARE => {
                disk.seek(SeekFrom::Current(size as i64))?;
            }
            CHUNK_CRC32 => {
                let skip = u64::from(total).saturating_sub(head.chunk_header_bytes);
                source.seek_relative(skip as i64)?;
            }
            other => return Err(invalid(format!("unknown sparse chunk type 0x{other:04X}"))),
        }
    }
    Ok(head.blocks * head.block)
}

/// Copies in large steps: `io::copy` would write 8 KiB at a time, minutes for a system image.
fn copy(source: &mut impl Read, disk: &mut impl Write, size: u64) -> io::Result<()> {
    let mut step = vec![0u8; size.min(COPY_STEP as u64) as usize];
    let mut left = size;
    while left > 0 {
        let count = left.min(step.len() as u64) as usize;
        source.read_exact(&mut step[..count]).map_err(|error| {
            if error.kind() == io::ErrorKind::UnexpectedEof {
                invalid("sparse image ends inside a raw chunk".into())
            } else {
                error
            }
        })?;
        disk.write_all(&step[..count])?;
        left -= count as u64;
    }
    Ok(())
}

fn fill(disk: &mut impl Write, pattern: [u8; 4], size: u64) -> io::Result<()> {
    let block: Vec<u8> = pattern.iter().copied().cycle().take(COPY_STEP).collect();
    let mut left = size;
    while left > 0 {
        let step = left.min(block.len() as u64) as usize;
        disk.write_all(&block[..step])?;
        left -= step as u64;
    }
    Ok(())
}
