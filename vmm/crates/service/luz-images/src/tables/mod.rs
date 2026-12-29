// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The tables of an Android image's logical partitions (`super.img`; AOSP `system/core/fs_mgr/liblp`): read with their
//! sums checked, and written for another set of partitions.

mod read;
mod write;

use sha2::{Digest, Sha256};

pub const SECTOR: u64 = 512;
/// An extent of zeros has no place in the image.
pub const LINEAR: u32 = 0;
const RESERVED: u64 = 4096;
const GEOMETRY: u64 = 4096;
const GEOMETRY_BYTES: usize = 52;
const METADATA: u64 = RESERVED + 2 * GEOMETRY;
const GEOMETRY_MAGIC: u32 = 0x616C_4467;
const HEADER_MAGIC: u32 = 0x414C_5030;
const MAJOR: u16 = 10;
/// The header of minor 0 and 1; minor 2 added flags.
const SHORT_HEADER: usize = 128;
const LONG_HEADER: usize = 256;
const DESCRIPTORS: usize = 80;
const FLAGS: usize = 128;
/// Our images: 65536 bytes, 3 slots.
const METADATA_MAX: u32 = 1 << 20;
const SLOTS_MAX: u32 = 8;
/// 32 TiB: sums of what the tables name do not overflow.
const SECTORS_MAX: u64 = 1 << 36;
const NAME: usize = 36;
/// Bytes of an entry: partitions, extents, groups, block devices.
const ENTRY: [usize; 4] = [52, 24, 48, 64];

/// A piece of a partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extent {
    pub sectors: u64,
    pub kind: u32,
    /// Its first sector in the image.
    pub place: u64,
    pub device: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub attributes: u32,
    pub group: u32,
    pub extents: Vec<Extent>,
}

impl Entry {
    /// What the partition holds.
    pub fn bytes(&self) -> u64 {
        let sectors = self
            .extents
            .iter()
            .fold(0u64, |all, e| all.saturating_add(e.sectors));
        sectors.saturating_mul(SECTOR)
    }
}

/// Partitions that share a size limit; 0: no limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub flags: u32,
    pub bytes_max: u64,
}

/// The disk partition the tables describe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub first_sector: u64,
    pub alignment: u32,
    pub alignment_offset: u32,
    pub bytes: u64,
    pub name: String,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tables {
    pub minor: u16,
    pub flags: u32,
    pub metadata_max: u32,
    pub slots: u32,
    pub block: u32,
    pub partitions: Vec<Entry>,
    pub groups: Vec<Group>,
    pub devices: Vec<Device>,
}

fn sum(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    parts.iter().for_each(|part| hasher.update(part));
    hasher.finalize().into()
}
