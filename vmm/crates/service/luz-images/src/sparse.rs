// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Writes an image in Android's sparse format (AOSP `libsparse/sparse_format.h`): blocks of zeros take no room.

use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::raw::{RAW, SPARSE_MAGIC, invalid};

pub const BLOCK: usize = 4096;
/// What a reader makes zeros of on an empty disk.
const NOTHING: u16 = 0xCAC3;
const HEADER: u16 = 28;
const CHUNK_HEADER: u16 = 12;

/// An image that grows from its start to its end.
pub struct SparseWriter {
    out: BufWriter<File>,
    blocks: u32,
    chunks: u32,
    /// Blocks of zeros not written down yet.
    empty: u32,
}

impl SparseWriter {
    pub fn create(path: &Path) -> io::Result<SparseWriter> {
        let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
        out.write_all(&[0; HEADER as usize])?;
        Ok(SparseWriter {
            out,
            blocks: 0,
            chunks: 0,
            empty: 0,
        })
    }

    /// The place in the image the next bytes go to.
    pub fn place(&self) -> u64 {
        u64::from(self.blocks) * BLOCK as u64
    }

    fn count(&mut self, blocks: u32) -> io::Result<()> {
        let all = self.blocks.checked_add(blocks);
        self.blocks = all.ok_or_else(|| invalid("an image that is too large"))?;
        Ok(())
    }

    fn chunk(&mut self, kind: u16, blocks: u32, data: &[u8]) -> io::Result<()> {
        self.chunks += 1;
        self.out.write_all(&kind.to_le_bytes())?;
        self.out.write_all(&[0; 2])?;
        self.out.write_all(&blocks.to_le_bytes())?;
        let bytes = u32::from(CHUNK_HEADER) + data.len() as u32;
        self.out.write_all(&bytes.to_le_bytes())?;
        self.out.write_all(data)
    }

    fn flush_empty(&mut self) -> io::Result<()> {
        if self.empty > 0 {
            let blocks = std::mem::take(&mut self.empty);
            self.chunk(NOTHING, blocks, &[])?;
        }
        Ok(())
    }

    /// Writes `data`, whole blocks of a few mebibytes at most.
    pub fn write(&mut self, data: &[u8]) -> io::Result<()> {
        if !data.len().is_multiple_of(BLOCK) || data.len() > 1 << 30 {
            return Err(invalid("a part of an image that is not whole blocks"));
        }
        self.count((data.len() / BLOCK) as u32)?;
        let (blocks, _) = data.as_chunks::<BLOCK>();
        let is_empty = |block: &[u8; BLOCK]| block.iter().all(|byte| *byte == 0);
        let mut at = 0;
        for run in blocks.chunk_by(|a, b| is_empty(a) == is_empty(b)) {
            let bytes = run.len() * BLOCK;
            if is_empty(&run[0]) {
                self.empty += run.len() as u32;
            } else {
                self.flush_empty()?;
                self.chunk(RAW, run.len() as u32, &data[at..at + bytes])?;
            }
            at += bytes;
        }
        Ok(())
    }

    /// Zeros up to the place `to`.
    pub fn skip_to(&mut self, to: u64) -> io::Result<()> {
        let ahead = to.checked_sub(self.place());
        let ahead = ahead.filter(|bytes| bytes.is_multiple_of(BLOCK as u64));
        let ahead = ahead.ok_or_else(|| invalid("a place of an image out of order"))?;
        let blocks = u32::try_from(ahead / BLOCK as u64)
            .map_err(|_| invalid("an image that is too large"))?;
        self.count(blocks)?;
        self.empty += blocks;
        Ok(())
    }

    /// Writes the header; the image is on the disk then.
    pub fn finish(mut self) -> io::Result<()> {
        self.flush_empty()?;
        let mut header = SPARSE_MAGIC.to_le_bytes().to_vec();
        for value in [1, 0, HEADER, CHUNK_HEADER] {
            header.extend(value.to_le_bytes());
        }
        for value in [BLOCK as u32, self.blocks, self.chunks, 0] {
            header.extend(value.to_le_bytes());
        }
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header)?;
        self.out.flush()?;
        self.out.get_ref().sync_all()
    }
}
