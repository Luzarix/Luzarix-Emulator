// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The places of an Android image's logical partitions in its `super.img`: where `product` and the others lie, read
//! only. An image of one partition alone is one too.

use std::io;

use crate::raw::{RawImage, invalid};
use crate::tables::{Entry, LINEAR, SECTOR, Tables};

/// One partition: its pieces in the image, `(place, length)` in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    pub name: String,
    pieces: Vec<(u64, u64)>,
}

impl Partition {
    /// The whole of an image of one partition.
    pub fn alone(name: &str, image: &RawImage) -> Partition {
        Partition {
            name: name.into(),
            pieces: vec![(0, image.bytes())],
        }
    }

    pub fn bytes(&self) -> u64 {
        let lengths = self.pieces.iter().map(|(_, len)| *len);
        lengths.fold(0, u64::saturating_add)
    }

    pub fn read_at(&self, image: &mut RawImage, mut at: u64, mut out: &mut [u8]) -> io::Result<()> {
        for (place, len) in &self.pieces {
            if out.is_empty() {
                break;
            }
            if at >= *len {
                at -= len;
                continue;
            }
            let n = usize::try_from(len - at).unwrap_or(usize::MAX);
            let (now, rest) = out.split_at_mut(n.min(out.len()));
            image.read_at(place + at, now)?;
            (at, out) = (0, rest);
        }
        if out.is_empty() {
            Ok(())
        } else {
            Err(invalid("a place behind the end of the partition"))
        }
    }
}

/// The place of `entry`; an error when a piece is not in this image.
pub fn place(entry: &Entry) -> io::Result<Partition> {
    let mut pieces = Vec::new();
    for extent in &entry.extents {
        if extent.kind != LINEAR || extent.device != 0 {
            return Err(invalid(
                "a partition that is not in one piece of this image",
            ));
        }
        let bytes = |sectors: u64| sectors.checked_mul(SECTOR);
        let piece = bytes(extent.place).zip(bytes(extent.sectors));
        let piece = piece.filter(|(at, len)| at.checked_add(*len).is_some());
        pieces.push(piece.ok_or_else(|| invalid("a partition outside the image"))?);
    }
    Ok(Partition {
        name: entry.name.clone(),
        pieces,
    })
}

/// The partitions that have content, by the names of the metadata (`product_a`).
pub fn read(image: &mut RawImage) -> io::Result<Vec<Partition>> {
    let tables = Tables::read(image)?;
    let filled = tables.partitions.iter().filter(|p| !p.extents.is_empty());
    filled.map(place).collect()
}

/// The partition `name` of the first slot, which the board starts; images without slots have the plain name.
pub fn find<'a>(all: &'a [Partition], name: &str) -> Option<&'a Partition> {
    let own = |p: &&Partition| p.name.strip_suffix("_a").unwrap_or(&p.name) == name;
    all.iter().find(own)
}
