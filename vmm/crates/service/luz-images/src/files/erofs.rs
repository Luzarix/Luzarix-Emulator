// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! erofs (Linux `fs/erofs/erofs_fs.h`) with blocks of 4 KiB; the content of files that are not compressed.

use std::io;

use super::{Disk, Kind, Named, Node, Piece};
use crate::raw::{invalid, u16_at, u32_at, u64_at};

const MAGIC: u32 = 0xE0F5_E1E2;
const SUPERBLOCK: u64 = 1024;
const BLOCK: u64 = 4096;
const BLOCK_BITS: u8 = 12;
const SLOT: u64 = 32;
const PLAIN: u16 = 0;
/// The end of the file lies beside its inode.
const END_BESIDE: u16 = 2;
const FOLDER: u8 = 2;

pub struct Erofs {
    pub bytes: u64,
    pub root: u64,
    inodes: u64,
}

impl Erofs {
    pub fn open(disk: &mut Disk) -> io::Result<Erofs> {
        let mut sb = [0u8; 128];
        disk.read_at(SUPERBLOCK, &mut sb)?;
        if u32_at(&sb, 0) != MAGIC {
            return Err(invalid("neither an ext4 nor an erofs file system"));
        }
        if sb[12] != BLOCK_BITS {
            return Err(invalid("an erofs file system with blocks other than 4 KiB"));
        }
        Ok(Erofs {
            bytes: u64::from(u32_at(&sb, 36)) * BLOCK,
            root: u64::from(u16_at(&sb, 14)),
            inodes: u64::from(u32_at(&sb, 40)) * BLOCK,
        })
    }

    pub fn node(&self, disk: &mut Disk, id: u64) -> io::Result<Node> {
        let place = id
            .checked_mul(SLOT)
            .and_then(|at| at.checked_add(self.inodes));
        let place = place.ok_or_else(|| invalid("a file outside the partition"))?;
        let mut raw = [0u8; 64];
        disk.read_at(place, &mut raw[..32])?;
        let format = u16_at(&raw, 0);
        let long = format & 1 == 1;
        if long {
            disk.read_at(place, &mut raw)?;
        }
        let bytes = if long {
            u64_at(&raw, 8)
        } else {
            u64::from(u32_at(&raw, 8))
        };
        let xattrs = match u64::from(u16_at(&raw, 2)) {
            0 => 0,
            count => 12 + (count - 1) * 4,
        };
        let beside = place + if long { 64 } else { 32 } + xattrs;
        let blocks = u64::from(u32_at(&raw, 16)) * BLOCK;
        Ok(Node {
            kind: Kind::of_mode(u16_at(&raw, 4)),
            bytes,
            pieces: pieces(format >> 1 & 7, bytes, blocks, beside),
        })
    }
}

fn pieces(layout: u16, bytes: u64, blocks: u64, beside: u64) -> Result<Vec<Piece>, &'static str> {
    let end = match layout {
        PLAIN => 0,
        END_BESIDE if bytes > 0 => (bytes - 1) % BLOCK + 1,
        END_BESIDE => 0,
        1 | 3 => return Err("a compressed erofs file system: this service reads plain ones"),
        _ => return Err("an erofs file system of a kind this service does not read"),
    };
    let whole = Piece {
        start: 0,
        bytes: bytes - end,
        place: Some(blocks),
    };
    let last = Piece {
        start: bytes - end,
        bytes: end,
        place: Some(beside),
    };
    Ok([whole, last].into_iter().filter(|p| p.bytes > 0).collect())
}

pub fn entries(data: &[u8]) -> io::Result<Vec<Named>> {
    let entries = luz_layers::erofs::entries(data)?.into_iter();
    let named = entries.map(|(name, node, kind)| Named {
        name,
        node,
        folder: kind == FOLDER,
    });
    Ok(named.collect())
}
