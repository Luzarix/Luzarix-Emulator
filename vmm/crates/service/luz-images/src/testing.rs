// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Small images for tests: an ext4 file system, an erofs one, and a `super.img` of partitions.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::tables::{Device, Entry, Extent, Group, LINEAR, Tables};

const BLOCK: usize = 4096;
const INODE: usize = 256;
const FILES: usize = 128;
const FIRST: usize = 11;
const TABLE: usize = 4;

/// A folder of a test, deleted with it.
pub struct Dir(pub PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn dir(tag: &str) -> Dir {
    let dir = std::env::temp_dir().join(format!("luz-images-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("img")).unwrap();
    Dir(dir)
}

#[derive(Clone)]
pub enum Item {
    Folder,
    File(Vec<u8>),
    Link(&'static str),
}

pub fn file(text: &str) -> Item {
    Item::File(text.as_bytes().to_vec())
}

fn put(image: &mut [u8], at: usize, value: &[u8]) {
    image[at..at + value.len()].copy_from_slice(value);
}

/// `[magic, entries, room, depth]` of a block of a file's tree, then its entries.
fn tree(depth: u16, entries: &[[u32; 3]]) -> Vec<u8> {
    let mut raw = Vec::new();
    for value in [0xF30A, entries.len() as u16, 340, depth, 0, 0] {
        raw.extend(value.to_le_bytes());
    }
    entries
        .iter()
        .flatten()
        .for_each(|value| raw.extend(value.to_le_bytes()));
    raw
}

struct Ext4 {
    image: Vec<u8>,
}

impl Ext4 {
    fn append(&mut self, data: &[u8]) -> u32 {
        let block = self.image.len() / BLOCK;
        self.image.extend(data);
        self.image
            .resize(self.image.len().next_multiple_of(BLOCK), 0);
        block as u32
    }

    fn inode(&mut self, id: usize, mode: u16, bytes: usize, flags: u32, map: &[u8]) {
        let at = TABLE * BLOCK + (id - 1) * INODE;
        put(&mut self.image, at, &mode.to_le_bytes());
        put(&mut self.image, at + 4, &(bytes as u32).to_le_bytes());
        put(&mut self.image, at + 32, &flags.to_le_bytes());
        put(&mut self.image, at + 40, map);
    }

    /// Content of up to two blocks is one extent; longer content is one extent for each block, in a tree of two levels.
    fn content(&mut self, id: usize, mode: u16, data: &[u8]) {
        let blocks = data.len().div_ceil(BLOCK) as u32;
        let first = self.append(data);
        let map = if blocks > 2 {
            let extents: Vec<[u32; 3]> = (0..blocks).map(|n| [n, 1, first + n]).collect();
            let leaf = self.append(&tree(0, &extents));
            tree(1, &[[0, leaf, 0]])
        } else {
            tree(0, &[[0, blocks, first]])
        };
        self.inode(id, mode, data.len(), 0x8_0000, &map);
    }
}

/// An ext4 file system with `items` by their paths; folders above them are made.
pub fn ext4(items: &[(&str, Item)]) -> Vec<u8> {
    let mut all: BTreeMap<String, Item> = BTreeMap::from([(String::new(), Item::Folder)]);
    for (path, item) in items {
        for (at, _) in path.match_indices('/') {
            all.entry(path[..at].into()).or_insert(Item::Folder);
        }
        all.insert((*path).into(), item.clone());
    }
    let id = |path: &str| match all.keys().position(|p| p == path).unwrap() {
        0 => 2,
        n => FIRST + n,
    };
    let mut disk = Ext4 {
        image: vec![0; (TABLE + FILES * INODE / BLOCK) * BLOCK],
    };
    for (path, item) in &all {
        match item {
            Item::File(data) => disk.content(id(path), 0o100_755, data),
            Item::Link(to) => disk.inode(id(path), 0o120_777, to.len(), 0, to.as_bytes()),
            Item::Folder => {
                let inside = all.iter().filter(|(p, _)| {
                    !p.is_empty() && p.rsplit_once('/').map_or("", |(above, _)| above) == path
                });
                let mut entries = vec![(id(path), 2u8, "."), (2, 2, "..")];
                entries.extend(inside.map(|(p, item)| {
                    let kind = match item {
                        Item::Folder => 2,
                        Item::File(_) => 1,
                        Item::Link(_) => 7,
                    };
                    (id(p), kind, p.rsplit('/').next().unwrap_or(p))
                }));
                disk.content(id(path), 0o040_755, &folder(&entries));
            }
        }
    }
    superblock(&mut disk.image);
    disk.image
}

fn folder(entries: &[(usize, u8, &str)]) -> Vec<u8> {
    let mut block = Vec::new();
    for (n, (id, kind, name)) in entries.iter().enumerate() {
        let bytes = match n + 1 == entries.len() {
            true => BLOCK - block.len(),
            false => (8 + name.len()).next_multiple_of(4),
        };
        let end = block.len() + bytes;
        block.extend((*id as u32).to_le_bytes());
        block.extend((bytes as u16).to_le_bytes());
        block.extend([name.len() as u8, *kind]);
        block.extend(name.as_bytes());
        block.resize(end, 0);
    }
    block
}

fn superblock(image: &mut [u8]) {
    let blocks = (image.len() / BLOCK) as u32;
    for (at, value) in [
        (0, FILES as u32),
        (4, blocks),
        (24, 2),
        (40, FILES as u32),
        (96, 0x42),
    ] {
        put(image, 1024 + at, &value.to_le_bytes());
    }
    put(image, 1024 + 56, &0xEF53u16.to_le_bytes());
    put(image, 1024 + 88, &(INODE as u16).to_le_bytes());
    put(image, BLOCK + 8, &(TABLE as u32).to_le_bytes());
}

/// An erofs file system with the files `items`.
pub fn erofs(dir: &Path, items: &[(&str, &str)]) -> Vec<u8> {
    let tree = dir.join("tree");
    let _ = fs::remove_dir_all(&tree);
    for (path, text) in items {
        let path = tree.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let image = dir.join("tree.img");
    luz_layers::erofs::build(&tree, &image, luz_layers::LABEL).unwrap();
    fs::read(image).unwrap()
}

/// A raw `super.img` of 64 MiB, its first partition at 1 MiB; each partition lies in as many pieces as it is given.
pub fn disk(partitions: &[(&str, &[&[u8]])]) -> Vec<u8> {
    let mut image = vec![0u8; 1 << 20];
    let mut entries = Vec::new();
    for (name, pieces) in partitions {
        let mut extents = Vec::new();
        for piece in *pieces {
            extents.push(Extent {
                sectors: (piece.len() / 512) as u64,
                kind: LINEAR,
                place: (image.len() / 512) as u64,
                device: 0,
            });
            image.extend(*piece);
            image.resize(image.len().next_multiple_of(1 << 20), 0);
        }
        entries.push(Entry {
            name: (*name).into(),
            attributes: 1,
            group: 1,
            extents,
        });
    }
    image.resize(64 << 20, 0);
    let group = |name: &str, bytes_max| Group {
        name: name.into(),
        flags: 0,
        bytes_max,
    };
    let tables = Tables {
        minor: 2,
        flags: 1,
        metadata_max: 65536,
        slots: 3,
        block: 4096,
        partitions: entries,
        groups: vec![group("default", 0), group("board_a", 32 << 20)],
        devices: vec![Device {
            first_sector: 2048,
            alignment: 1 << 20,
            alignment_offset: 0,
            bytes: image.len() as u64,
            name: "super".into(),
            flags: 0,
        }],
    };
    let start = tables.render().unwrap();
    image[..start.len()].copy_from_slice(&start);
    image
}
