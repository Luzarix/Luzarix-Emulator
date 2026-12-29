// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A read-only erofs image of a folder: data uncompressed and block-aligned (`EROFS_INODE_FLAT_PLAIN`), compact
//! inodes, one SELinux label, every file owned by root with mode 0644 (folders 0755) unless [`Extras`] says otherwise —
//! what a layer needs (ADR 0012, ADR 0033). Format: Linux `fs/erofs/erofs_fs.h`. Layout: block 0 holds the superblock, the inodes follow from
//! block 1 (the root first, so its node number fits the superblock's 16 bits), then folder blocks, then file data.

mod encode;
mod read;
#[cfg(test)]
mod tests;
mod tree;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use encode::{inode, superblock, xattr_body};
pub use read::{entries, extract};
use tree::{allocate, assign_nids, scan};

const BLOCK: u64 = 4096;
const BLOCK_BITS: u8 = 12;
const SUPERBLOCK_OFFSET: u64 = 1024;
const MAGIC: u32 = 0xE0F5_E1E2;
const META_BLKADDR: u64 = 1;
const SLOT: u64 = 32;
const DIRENT: usize = 12;
const NAME_MAX: usize = 255;
const XATTR_INDEX_SECURITY: u8 = 6;
const FT_REG: u8 = 1;
const FT_DIR: u8 = 2;
const FT_CHRDEV: u8 = 3;
const S_IFREG: u16 = 0o100_000;
const S_IFDIR: u16 = 0o040_000;
const S_IFCHR: u16 = 0o020_000;
const COPY_PIECE: usize = 1 << 20;
const BUILD_TIME: u64 = 1_230_768_000; // as AOSP builds: 2009-01-01

/// What a built image holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub files: u64,
    pub folders: u64,
    pub size_bytes: u64,
}

/// Rights and owner of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    pub mode: u16,
    pub uid: u16,
    pub gid: u16,
}

impl Access {
    const FILE: Access = Access {
        mode: 0o644,
        uid: 0,
        gid: 0,
    };
    const FOLDER: Access = Access {
        mode: 0o755,
        ..Access::FILE
    };
}

/// What the folder on the host cannot say, by path in it with `/`.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// Files with rights or an owner of their own.
    pub access: BTreeMap<String, Access>,
    /// What the device must not see of the partition below: a whiteout of overlayfs, a character device 0/0. Its folder
    /// must exist.
    pub removed: BTreeSet<String>,
}

enum Kind {
    Folder(Vec<usize>),
    File(PathBuf, u64),
    Removed,
}

struct Node {
    name: Vec<u8>,
    parent: usize,
    kind: Kind,
    access: Access,
    nid: u64,
    blkaddr: u64,
    size: u64,
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Writes the image of `source` to `image`, every inode labeled `label` (e.g. `u:object_r:system_file:s0`).
pub fn build(source: &Path, image: &Path, label: &str) -> io::Result<Summary> {
    build_with(source, image, label, &Extras::default(), &mut |_, _| true)
}

/// [`build`] with `extras`. `step` hears how many more bytes are written, of how many together; its `false` ends the work
/// with [`io::ErrorKind::Interrupted`].
pub fn build_with(
    source: &Path,
    image: &Path,
    label: &str,
    extras: &Extras,
    step: &mut dyn FnMut(u64, u64) -> bool,
) -> io::Result<Summary> {
    let mut nodes = scan(source, extras)?;
    let mut value = label.as_bytes().to_vec();
    value.push(0);
    let xattrs = xattr_body(&value);
    let inode_end = assign_nids(&mut nodes, 32 + xattrs.len() as u64)?;
    let (folders, blocks) = allocate(&mut nodes, inode_end);
    let mut out = File::create(image)?;
    out.seek(SeekFrom::Start(SUPERBLOCK_OFFSET))?;
    out.write_all(&superblock(nodes[0].nid, nodes.len() as u64, blocks))?;
    for index in 0..nodes.len() {
        out.seek(SeekFrom::Start(
            META_BLKADDR * BLOCK + nodes[index].nid * SLOT,
        ))?;
        out.write_all(&inode(&nodes, index, index as u32 + 1, &xattrs))?;
    }
    for (index, folder) in &folders {
        for (i, block) in folder.iter().enumerate() {
            out.seek(SeekFrom::Start((nodes[*index].blkaddr + i as u64) * BLOCK))?;
            out.write_all(block)?;
        }
    }
    let mut summary = Summary {
        files: 0,
        folders: folders.len() as u64,
        size_bytes: blocks * BLOCK,
    };
    let total = nodes.iter().map(|node| match node.kind {
        Kind::File(_, size) => size,
        _ => 0,
    });
    let total = total.sum();
    let mut buffer = vec![0u8; COPY_PIECE];
    for node in &nodes {
        if let Kind::File(path, size) = &node.kind {
            out.seek(SeekFrom::Start(node.blkaddr * BLOCK))?;
            let mut file = File::open(path)?.take(*size + 1);
            let mut copied = 0;
            loop {
                let n = file.read(&mut buffer)?;
                if !step(n as u64, total) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                if n == 0 {
                    break;
                }
                out.write_all(&buffer[..n])?;
                copied += n as u64;
            }
            if copied != *size {
                return Err(invalid(format!(
                    "{}: changed while the layer was built",
                    path.display()
                )));
            }
            summary.files += 1;
        }
    }
    out.set_len(blocks * BLOCK)?;
    out.sync_all()?;
    Ok(summary)
}
