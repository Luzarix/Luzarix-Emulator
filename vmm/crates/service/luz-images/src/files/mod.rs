// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The folders and files of a partition, read without mounting it: ext4, as system images alone have it, and erofs, as
//! ours. An image is a file from somewhere else: every size, place and count of it is checked before its use.

mod erofs;
mod ext4;

use std::io;

use crate::partitions::Partition;
use crate::raw::{RawImage, invalid};

/// Folders of an Android image take a few blocks.
const FOLDER_MAX: u64 = 16 << 20;
/// Folders in folders; Android's paths have less than ten.
const DEPTH_MAX: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder,
    Link,
    Other,
}

impl Kind {
    fn of_mode(mode: u16) -> Kind {
        match mode & 0o170_000 {
            0o100_000 => Kind::File,
            0o040_000 => Kind::Folder,
            0o120_000 => Kind::Link,
            _ => Kind::Other,
        }
    }
}

/// A part of a file's content.
struct Piece {
    /// Where in the file.
    start: u64,
    bytes: u64,
    /// Where in the partition; zeros without one.
    place: Option<u64>,
}

struct Node {
    kind: Kind,
    bytes: u64,
    /// In the order of the file; or why its content cannot be read here.
    pieces: Result<Vec<Piece>, &'static str>,
}

struct Named {
    name: String,
    node: u64,
    folder: bool,
}

/// The partition a file system lies in.
struct Disk<'a> {
    image: &'a mut RawImage,
    partition: &'a Partition,
}

impl Disk<'_> {
    fn read_at(&mut self, at: u64, out: &mut [u8]) -> io::Result<()> {
        self.partition.read_at(self.image, at, out)
    }
}

enum System {
    Ext4(ext4::Ext4),
    Erofs(erofs::Erofs),
}

pub struct Files<'a> {
    disk: Disk<'a>,
    system: System,
}

impl<'a> Files<'a> {
    pub fn open(image: &'a mut RawImage, partition: &'a Partition) -> io::Result<Files<'a>> {
        let mut disk = Disk { image, partition };
        let system = match ext4::Ext4::open(&mut disk)? {
            Some(ext4) => System::Ext4(ext4),
            None => System::Erofs(erofs::Erofs::open(&mut disk)?),
        };
        Ok(Files { disk, system })
    }

    /// What the file system takes, as it says itself.
    pub fn bytes(&self) -> u64 {
        match &self.system {
            System::Ext4(ext4) => ext4.bytes,
            System::Erofs(erofs) => erofs.bytes,
        }
    }

    fn node(&mut self, id: u64) -> io::Result<Node> {
        match &self.system {
            System::Ext4(ext4) => ext4.node(&mut self.disk, id),
            System::Erofs(erofs) => erofs.node(&mut self.disk, id),
        }
    }

    /// The first `most` bytes of a file or folder.
    fn content(&mut self, node: &Node, most: u64) -> io::Result<Vec<u8>> {
        let pieces = node.pieces.as_ref().map_err(|why| invalid(why))?;
        let size = usize::try_from(node.bytes.min(most))
            .map_err(|_| invalid("a file that is too large"))?;
        let mut data = vec![0u8; size];
        for piece in pieces {
            let Some(place) = piece.place else { continue };
            if piece.start >= size as u64 {
                break;
            }
            let start = piece.start as usize;
            let bytes = piece.bytes.min((size - start) as u64) as usize;
            self.disk.read_at(place, &mut data[start..start + bytes])?;
        }
        Ok(data)
    }

    fn entries(&mut self, folder: &Node) -> io::Result<Vec<Named>> {
        if folder.bytes > FOLDER_MAX {
            return Err(invalid("a folder that is too large"));
        }
        let data = self.content(folder, FOLDER_MAX)?;
        match &self.system {
            System::Ext4(ext4) => ext4.entries(&data),
            System::Erofs(_) => erofs::entries(&data),
        }
    }

    /// The file or folder at `path` (`system/build.prop`); links are not followed.
    fn find(&mut self, path: &str) -> io::Result<Option<Node>> {
        let root = match &self.system {
            System::Ext4(_) => ext4::ROOT,
            System::Erofs(erofs) => erofs.root,
        };
        let mut node = self.node(root)?;
        let names = path.split('/').filter(|name| !name.is_empty());
        for name in names.take(DEPTH_MAX) {
            if node.kind != Kind::Folder {
                return Ok(None);
            }
            let entries = self.entries(&node)?;
            let Some(entry) = entries.into_iter().find(|entry| entry.name == name) else {
                return Ok(None);
            };
            node = self.node(entry.node)?;
        }
        Ok(Some(node))
    }

    /// What is at `path`.
    pub fn look(&mut self, path: &str) -> io::Result<Option<Kind>> {
        Ok(self.find(path)?.map(|node| node.kind))
    }

    /// The content of the file at `path`, of at most `most` bytes; none when there is no such file.
    pub fn read(&mut self, path: &str, most: u64) -> io::Result<Option<Vec<u8>>> {
        let node = self.find(path)?.filter(|node| node.kind == Kind::File);
        let Some(node) = node else { return Ok(None) };
        if node.bytes > most {
            return Err(invalid("a file that is larger than such a file is"));
        }
        self.content(&node, most).map(Some)
    }

    /// The first `most` bytes of the file at `path`.
    pub fn start(&mut self, path: &str, most: u64) -> io::Result<Option<Vec<u8>>> {
        let node = self.find(path)?.filter(|node| node.kind == Kind::File);
        node.map(|node| self.content(&node, most)).transpose()
    }

    /// What the folder `path` holds, each with whether it is a folder; empty when there is no such folder.
    pub fn list(&mut self, path: &str) -> io::Result<Vec<(String, bool)>> {
        let node = self.find(path)?.filter(|node| node.kind == Kind::Folder);
        let Some(node) = node else {
            return Ok(Vec::new());
        };
        let entries = self.entries(&node)?.into_iter();
        Ok(entries.map(|entry| (entry.name, entry.folder)).collect())
    }
}

#[cfg(test)]
mod tests;
