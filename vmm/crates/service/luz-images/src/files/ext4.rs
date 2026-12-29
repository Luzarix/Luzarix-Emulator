// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! ext4 (Linux `Documentation/filesystems/ext4/`) as Android's `mke2fs` makes it: files in extents, folders as lists. The
//! index of a large folder looks like an empty entry to a reader of the list.

use std::io;

use super::{Disk, Kind, Named, Node, Piece};
use crate::raw::{invalid, u16_at, u32_at};

pub const ROOT: u64 = 2;
const SUPERBLOCK: u64 = 1024;
const MAGIC: u16 = 0xEF53;
/// The guest's kernel has pages of 4 KiB and mounts no larger blocks.
const BLOCK_BITS_MAX: u32 = 12;
/// Features (`s_feature_incompat`).
const JOURNAL_TO_PLAY: u32 = 0x4;
const LARGE: u32 = 0x80;
/// Compression, a journal alone, descriptors spread over the disk.
const UNREADABLE: u32 = 0x1 | 0x8 | 0x10;
/// Flags of a file.
const IN_EXTENTS: u32 = 0x8_0000;
const EXTENT_MAGIC: u16 = 0xF30A;
const EXTENT: usize = 12;
const DEPTH_MAX: u16 = 5;
/// Blocks of the tree of one file, and the pieces they may name.
const TREE_MAX: u32 = 4096;
const PIECES_MAX: usize = 1 << 16;
/// A longer extent is one of zeros.
const WRITTEN_MAX: u64 = 32768;
const FOLDER: u8 = 2;

pub struct Ext4 {
    pub bytes: u64,
    block: u64,
    descriptors: u64,
    descriptor: u64,
    files: u64,
    files_in_group: u64,
    inode: u64,
}

impl Ext4 {
    /// None when the partition has another file system.
    pub fn open(disk: &mut Disk) -> io::Result<Option<Ext4>> {
        let mut sb = [0u8; 1024];
        disk.read_at(SUPERBLOCK, &mut sb)?;
        if u16_at(&sb, 56) != MAGIC {
            return Ok(None);
        }
        let bits = u32_at(&sb, 24).saturating_add(10);
        if bits > BLOCK_BITS_MAX {
            return Err(invalid(
                "an ext4 file system with blocks larger than the 4 KiB pages of the guest's kernel",
            ));
        }
        let features = u32_at(&sb, 96);
        if features & JOURNAL_TO_PLAY != 0 {
            return Err(invalid(
                "an ext4 file system that was not closed properly (run e2fsck on it)",
            ));
        }
        if features & UNREADABLE != 0 {
            return Err(invalid(
                "an ext4 file system of a kind this service does not read",
            ));
        }
        let large = features & LARGE != 0;
        let high = if large { u32_at(&sb, 336) } else { 0 };
        let blocks = u64::from(high) << 32 | u64::from(u32_at(&sb, 4));
        let descriptor = if large { u16_at(&sb, 254).max(64) } else { 32 };
        let ext4 = Ext4 {
            bytes: blocks.saturating_mul(1 << bits),
            block: 1 << bits,
            descriptors: (u64::from(u32_at(&sb, 20)) + 1) << bits,
            descriptor: u64::from(descriptor),
            files: u64::from(u32_at(&sb, 0)),
            files_in_group: u64::from(u32_at(&sb, 40)),
            inode: u64::from(u16_at(&sb, 88)),
        };
        if ext4.files_in_group == 0 || !(128..=4096).contains(&ext4.inode) {
            return Err(invalid("a damaged ext4 file system"));
        }
        Ok(Some(ext4))
    }

    /// The place of a block of the partition.
    fn place(&self, block: u64) -> io::Result<u64> {
        let place = block.checked_mul(self.block);
        place.ok_or_else(|| invalid("a block outside the partition"))
    }

    pub fn node(&self, disk: &mut Disk, id: u64) -> io::Result<Node> {
        if id == 0 || id > self.files {
            return Err(invalid("a file outside the file system"));
        }
        let (group, index) = (
            (id - 1) / self.files_in_group,
            (id - 1) % self.files_in_group,
        );
        let mut descriptor = [0u8; 64];
        let used = self.descriptor.min(64) as usize;
        let at = self.descriptors + group * self.descriptor;
        disk.read_at(at, &mut descriptor[..used])?;
        let table = u64::from(u32_at(&descriptor, 40)) << 32 | u64::from(u32_at(&descriptor, 8));
        let place = self.place(table)?.checked_add(index * self.inode);
        let place = place.ok_or_else(|| invalid("a file outside the partition"))?;
        let mut raw = [0u8; 128];
        disk.read_at(place, &mut raw)?;
        let kind = Kind::of_mode(u16_at(&raw, 0));
        let bytes = u64::from(u32_at(&raw, 108)) << 32 | u64::from(u32_at(&raw, 4));
        let extents = u32_at(&raw, 32) & IN_EXTENTS != 0;
        let pieces = if extents {
            let mut tree = Tree::default();
            self.walk(disk, &raw[40..100], None, &mut tree)?;
            Ok(tree.pieces)
        } else if bytes == 0 {
            Ok(Vec::new())
        } else {
            Err("a file of an ext4 file system that does not lie in extents")
        };
        Ok(Node {
            kind,
            bytes,
            pieces,
        })
    }

    /// The pieces below one block of a file's tree; `expected`: how many levels its parent says are left.
    fn walk(
        &self,
        disk: &mut Disk,
        raw: &[u8],
        expected: Option<u16>,
        tree: &mut Tree,
    ) -> io::Result<()> {
        let (count, depth) = (usize::from(u16_at(raw, 2)), u16_at(raw, 6));
        let sound = u16_at(raw, 0) == EXTENT_MAGIC
            && depth <= DEPTH_MAX
            && expected.is_none_or(|e| e == depth)
            && (count + 1) * EXTENT <= raw.len();
        tree.blocks += 1;
        if !sound || tree.blocks > TREE_MAX {
            return Err(invalid("a damaged file of an ext4 file system"));
        }
        for entry in raw.as_chunks::<EXTENT>().0.iter().skip(1).take(count) {
            if depth == 0 {
                tree.add(self.piece(entry)?)?;
                continue;
            }
            let block = u64::from(u16_at(entry, 8)) << 32 | u64::from(u32_at(entry, 4));
            let mut below = vec![0u8; self.block as usize];
            disk.read_at(self.place(block)?, &mut below)?;
            self.walk(disk, &below, Some(depth - 1), tree)?;
        }
        Ok(())
    }

    fn piece(&self, entry: &[u8]) -> io::Result<Piece> {
        let (start, blocks) = (u64::from(u32_at(entry, 0)), u64::from(u16_at(entry, 4)));
        let block = u64::from(u16_at(entry, 6)) << 32 | u64::from(u32_at(entry, 8));
        let written = blocks <= WRITTEN_MAX;
        let blocks = if written {
            blocks
        } else {
            blocks - WRITTEN_MAX
        };
        Ok(Piece {
            start: start * self.block,
            bytes: blocks * self.block,
            place: written.then(|| self.place(block)).transpose()?,
        })
    }

    pub fn entries(&self, data: &[u8]) -> io::Result<Vec<Named>> {
        let mut found = Vec::new();
        for block in data.chunks(self.block as usize) {
            let mut rest = block;
            while !rest.is_empty() {
                let (node, bytes) = (u32_at(rest, 0), usize::from(u16_at(rest, 4)));
                let entry = rest.get(..bytes).filter(|entry| entry.len() >= 8);
                let entry =
                    entry.ok_or_else(|| invalid("a damaged folder of an ext4 file system"))?;
                let name = entry.get(8..8 + usize::from(entry[6]));
                let name = name.ok_or_else(|| invalid("a name outside its folder"))?;
                if node != 0 && name != b"." && name != b".." {
                    found.push(Named {
                        name: String::from_utf8_lossy(name).into_owned(),
                        node: u64::from(node),
                        folder: entry[7] == FOLDER,
                    });
                }
                rest = &rest[bytes..];
            }
        }
        Ok(found)
    }
}

#[derive(Default)]
struct Tree {
    pieces: Vec<Piece>,
    blocks: u32,
}

impl Tree {
    /// Pieces follow each other: none is read twice.
    fn add(&mut self, piece: Piece) -> io::Result<()> {
        let end = self.pieces.last().map_or(0, |last| last.start + last.bytes);
        if piece.start < end || self.pieces.len() >= PIECES_MAX {
            return Err(invalid("a damaged file of an ext4 file system"));
        }
        self.pieces.push(piece);
        Ok(())
    }
}
