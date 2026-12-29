// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The on-disk records of an erofs image: superblock, compact inode, inline `security.selinux`.

use super::{
    BLOCK_BITS, BUILD_TIME, Kind, MAGIC, META_BLKADDR, Node, S_IFCHR, S_IFDIR, S_IFREG,
    XATTR_INDEX_SECURITY,
};

/// `security.selinux` in the inode's xattr body: header, one entry, 4-byte aligned.
pub(super) fn xattr_body(label: &[u8]) -> Vec<u8> {
    let name = b"selinux";
    let mut body = vec![0u8; 12];
    body.push(name.len() as u8);
    body.push(XATTR_INDEX_SECURITY);
    body.extend_from_slice(&(label.len() as u16).to_le_bytes());
    body.extend_from_slice(name);
    body.extend_from_slice(label);
    body.resize(body.len().next_multiple_of(4), 0);
    body
}

/// The compact inode (32 bytes) and its xattr body.
pub(super) fn inode(nodes: &[Node], index: usize, ino: u32, xattrs: &[u8]) -> Vec<u8> {
    let node = &nodes[index];
    let (mode, nlink) = match &node.kind {
        Kind::Folder(children) => {
            let folders = children
                .iter()
                .filter(|&&c| matches!(nodes[c].kind, Kind::Folder(_)))
                .count();
            (S_IFDIR, 2 + folders as u16)
        }
        Kind::File(..) => (S_IFREG, 1),
        // The device number stands where a file has its first block: 0/0 is a whiteout.
        Kind::Removed => (S_IFCHR, 1),
    };
    let mode = mode | node.access.mode;
    let mut out = vec![0u8; 32]; // i_format 0: compact, flat plain
    out[2..4].copy_from_slice(&(((xattrs.len() - 12) / 4 + 1) as u16).to_le_bytes());
    out[4..6].copy_from_slice(&mode.to_le_bytes());
    out[6..8].copy_from_slice(&nlink.to_le_bytes());
    out[8..12].copy_from_slice(&(node.size as u32).to_le_bytes());
    out[16..20].copy_from_slice(&(node.blkaddr as u32).to_le_bytes());
    out[20..24].copy_from_slice(&ino.to_le_bytes());
    out[24..26].copy_from_slice(&node.access.uid.to_le_bytes());
    out[26..28].copy_from_slice(&node.access.gid.to_le_bytes());
    out.extend_from_slice(xattrs);
    out
}

pub(super) fn superblock(root_nid: u64, inodes: u64, blocks: u64) -> Vec<u8> {
    let mut sb = vec![0u8; 128];
    sb[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    sb[12] = BLOCK_BITS;
    sb[14..16].copy_from_slice(&(root_nid as u16).to_le_bytes());
    sb[16..24].copy_from_slice(&inodes.to_le_bytes());
    sb[24..32].copy_from_slice(&BUILD_TIME.to_le_bytes());
    sb[36..40].copy_from_slice(&(blocks as u32).to_le_bytes());
    sb[40..44].copy_from_slice(&(META_BLKADDR as u32).to_le_bytes());
    sb[64..77].copy_from_slice(b"luzarix-layer");
    sb
}
