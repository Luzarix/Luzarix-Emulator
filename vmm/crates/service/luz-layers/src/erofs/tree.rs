// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The layout of an erofs image: the folder tree, node numbers, folder blocks and data placement.

use std::fs;
use std::io;
use std::path::Path;

use super::{
    Access, BLOCK, DIRENT, Extras, FT_CHRDEV, FT_DIR, FT_REG, Kind, META_BLKADDR, NAME_MAX, Node,
    SLOT, invalid,
};

fn node(name: Vec<u8>, parent: usize, kind: Kind, access: Access) -> Node {
    Node {
        name,
        parent,
        kind,
        access,
        nid: 0,
        blkaddr: 0,
        size: 0,
    }
}

/// The name of a folder's entry, when erofs and Android can have it.
fn name_of(entry: &fs::DirEntry) -> io::Result<String> {
    let path = entry.path();
    let name = entry
        .file_name()
        .into_string()
        .map_err(|_| invalid(format!("{}: name not UTF-8", path.display())))?;
    if name.len() > NAME_MAX {
        return Err(invalid(format!(
            "{}: name longer than {NAME_MAX} bytes",
            path.display()
        )));
    }
    Ok(name)
}

/// What is at `path`; its rights when the caller says nothing else.
fn kind_of(path: &Path) -> io::Result<(Kind, Access)> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        Ok((Kind::Folder(Vec::new()), Access::FOLDER))
    } else if meta.is_file() && meta.len() <= u64::from(u32::MAX) {
        Ok((Kind::File(path.to_path_buf(), meta.len()), Access::FILE))
    } else {
        Err(invalid(format!(
            "{}: only folders and files under 4 GiB",
            path.display()
        )))
    }
}

/// The tree under `source`: index 0 is the root; children sorted by name.
pub(super) fn scan(source: &Path, extras: &Extras) -> io::Result<Vec<Node>> {
    let root = Kind::Folder(Vec::new());
    let mut nodes = vec![node(Vec::new(), 0, root, Access::FOLDER)];
    let mut queue = vec![(0, source.to_path_buf(), String::new())];
    let (mut known, mut removed) = (0, 0);
    while let Some((index, folder, inner)) = queue.pop() {
        let mut entries = fs::read_dir(&folder)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        let mut children = Vec::new();
        for entry in entries {
            let name = name_of(&entry)?;
            let within = format!("{inner}{name}");
            if extras.removed.contains(&within) {
                return Err(invalid(format!("{within}: added and left out at once")));
            }
            let own = extras.access.get(&within).copied();
            known += usize::from(own.is_some());
            let (kind, access) = kind_of(&entry.path())?;
            children.push(nodes.len());
            if matches!(kind, Kind::Folder(_)) {
                queue.push((nodes.len(), entry.path(), within + "/"));
            }
            nodes.push(node(name.into_bytes(), index, kind, own.unwrap_or(access)));
        }
        let here = extras.removed.iter().filter_map(|path| {
            path.strip_prefix(&inner)
                .filter(|name| !name.is_empty() && !name.contains('/'))
        });
        for name in here {
            removed += 1;
            children.push(nodes.len());
            let name = name.as_bytes().to_vec();
            nodes.push(node(
                name,
                index,
                Kind::Removed,
                Access {
                    mode: 0,
                    ..Access::FILE
                },
            ));
        }
        nodes[index].kind = Kind::Folder(children);
    }
    if known != extras.access.len() || removed != extras.removed.len() {
        return Err(invalid(
            "rights or a removed path without its file or folder".into(),
        ));
    }
    Ok(nodes)
}

/// Node numbers: one inode record each, none across a block boundary. Returns the end of the inode area.
pub(super) fn assign_nids(nodes: &mut [Node], record: u64) -> io::Result<u64> {
    let start = META_BLKADDR * BLOCK;
    let mut offset = start;
    for node in nodes.iter_mut() {
        if offset % BLOCK + record > BLOCK {
            offset = offset.next_multiple_of(BLOCK);
        }
        node.nid = (offset - start) / SLOT;
        offset += record.next_multiple_of(SLOT);
    }
    if nodes[0].nid > u64::from(u16::MAX) {
        return Err(invalid("the root's node number does not fit".into()));
    }
    Ok(offset)
}

pub(super) fn file_type(node: &Node) -> u8 {
    match node.kind {
        Kind::Folder(_) => FT_DIR,
        Kind::File(..) => FT_REG,
        Kind::Removed => FT_CHRDEV,
    }
}

/// A folder's blocks: entries ("." and ".." too) sorted by name, each block its dirents and then their names.
pub(super) fn folder_blocks(nodes: &[Node], index: usize) -> Vec<Vec<u8>> {
    let Kind::Folder(children) = &nodes[index].kind else {
        return Vec::new();
    };
    let parent = nodes[nodes[index].parent].nid;
    let mut entries = vec![
        (&b"."[..], nodes[index].nid, FT_DIR),
        (&b".."[..], parent, FT_DIR),
    ];
    entries.extend(
        children
            .iter()
            .map(|&c| (nodes[c].name.as_slice(), nodes[c].nid, file_type(&nodes[c]))),
    );
    entries.sort_by(|a, b| a.0.cmp(b.0));
    let mut blocks = Vec::new();
    let mut rest = entries.as_slice();
    while !rest.is_empty() {
        let mut used = 0;
        let count = rest
            .iter()
            .take_while(|(name, ..)| {
                used += DIRENT + name.len();
                used <= BLOCK as usize
            })
            .count();
        let (group, tail) = rest.split_at(count);
        let mut block = vec![0u8; DIRENT * group.len()];
        let mut nameoff = block.len();
        for (i, (name, nid, kind)) in group.iter().enumerate() {
            let at = i * DIRENT;
            block[at..at + 8].copy_from_slice(&nid.to_le_bytes());
            block[at + 8..at + 10].copy_from_slice(&(nameoff as u16).to_le_bytes());
            block[at + 10] = *kind;
            nameoff += name.len();
        }
        group
            .iter()
            .for_each(|(name, ..)| block.extend_from_slice(name));
        blocks.push(block);
        rest = tail;
    }
    blocks
}

/// Each folder's node index and its blocks.
pub(super) type FolderBlocks = Vec<(usize, Vec<Vec<u8>>)>;

/// Places folders and files after the inode area; returns each folder's blocks and the image's block count.
pub(super) fn allocate(nodes: &mut [Node], inode_end: u64) -> (FolderBlocks, u64) {
    let mut next = inode_end.div_ceil(BLOCK);
    let mut folders = Vec::new();
    for index in 0..nodes.len() {
        if let Kind::Folder(_) = nodes[index].kind {
            let blocks = folder_blocks(nodes, index);
            let last = blocks.last().map_or(0, Vec::len) as u64;
            nodes[index].size = (blocks.len() as u64).saturating_sub(1) * BLOCK + last;
            nodes[index].blkaddr = next;
            next += blocks.len() as u64;
            folders.push((index, blocks));
        }
    }
    for node in nodes.iter_mut() {
        if let Kind::File(_, size) = node.kind {
            node.size = size;
            node.blkaddr = if size == 0 { 0 } else { next };
            next += size.div_ceil(BLOCK);
        }
    }
    (folders, next)
}
