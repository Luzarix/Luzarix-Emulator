// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! GUID partition tables, as `rom/pipeline/luzrom/gpt.py`: protective MBR, primary and backup GPT, partitions
//! aligned to 1 MiB, name-based GUIDs (UUID v5 in the URL namespace) so that the same device gets the same disk.

use std::io::{self, Seek, SeekFrom, Write};
use std::path::PathBuf;

use sha1::{Digest, Sha1};

pub const SECTOR: u64 = 512;
pub const ALIGN: u64 = 1024 * 1024;
const ENTRIES: u32 = 128;
const ENTRY_BYTES: u32 = 128;
const ENTRY_SECTORS: u64 = (ENTRIES * ENTRY_BYTES) as u64 / SECTOR;
/// Linux filesystem data, `0FC63DAF-8483-4772-8E79-3D69D8477DE4`.
const LINUX_DATA: [u8; 16] = [
    0x0F, 0xC6, 0x3D, 0xAF, 0x84, 0x83, 0x47, 0x72, 0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4,
];
/// RFC 4122 namespace for URLs, `6ba7b811-9dad-11d1-80b4-00c04fd430c8`.
const NAMESPACE_URL: [u8; 16] = [
    0x6b, 0xa7, 0xb8, 0x11, 0x9d, 0xad, 0x11, 0xd1, 0x80, 0xb4, 0x00, 0xc0, 0x4f, 0xd4, 0x30, 0xc8,
];

/// One partition: its size in bytes (rounded up to 1 MiB by [`layout`]) and where its content comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    pub name: String,
    pub size: u64,
    /// Raw or Android sparse file; `None`: zeros.
    pub source: Option<PathBuf>,
    pub first_lba: u64,
}

impl Partition {
    pub fn empty(name: &str, size: u64) -> Partition {
        Partition {
            name: name.into(),
            size,
            source: None,
            first_lba: 0,
        }
    }

    pub fn from_file(name: &str, source: PathBuf) -> Partition {
        Partition {
            name: name.into(),
            size: 0,
            source: Some(source),
            first_lba: 0,
        }
    }

    pub fn last_lba(&self) -> u64 {
        self.first_lba + self.size / SECTOR - 1
    }
}

/// Places the partitions; returns the disk size in bytes (backup GPT included).
pub fn layout(partitions: &mut [Partition]) -> u64 {
    let mut offset = ALIGN;
    for part in partitions.iter_mut() {
        part.size = part.size.div_ceil(ALIGN) * ALIGN;
        part.first_lba = offset / SECTOR;
        offset += part.size;
    }
    offset + ALIGN
}

/// UUID v5 of `name` in the URL namespace, in the mixed-endian byte order GPT stores (`bytes_le`).
pub fn uuid5_le(name: &str) -> [u8; 16] {
    let mut hasher = Sha1::new();
    hasher.update(NAMESPACE_URL);
    hasher.update(name.as_bytes());
    let digest = hasher.finalize();
    let mut uuid = [0u8; 16];
    uuid.copy_from_slice(&digest[..16]);
    uuid[6] = (uuid[6] & 0x0F) | 0x50;
    uuid[8] = (uuid[8] & 0x3F) | 0x80;
    to_le(uuid)
}

fn to_le(mut uuid: [u8; 16]) -> [u8; 16] {
    uuid[0..4].reverse();
    uuid[4..6].reverse();
    uuid[6..8].reverse();
    uuid
}

fn entries(partitions: &[Partition], seed: &str) -> Vec<u8> {
    let mut table = Vec::with_capacity((ENTRIES * ENTRY_BYTES) as usize);
    for part in partitions {
        table.extend_from_slice(&to_le(LINUX_DATA));
        table.extend_from_slice(&uuid5_le(&format!("{seed}/{}", part.name)));
        table.extend_from_slice(&part.first_lba.to_le_bytes());
        table.extend_from_slice(&part.last_lba().to_le_bytes());
        table.extend_from_slice(&0u64.to_le_bytes());
        let mut name: Vec<u8> = part
            .name
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        name.resize(72, 0);
        table.extend_from_slice(&name);
    }
    table.resize((ENTRIES * ENTRY_BYTES) as usize, 0);
    table
}

struct Header {
    current: u64,
    backup: u64,
    entries_lba: u64,
    last_usable: u64,
    disk: [u8; 16],
    entries_crc: u32,
}

fn header(fields: &Header) -> Vec<u8> {
    let pack = |header_crc: u32| {
        let mut out = Vec::with_capacity(SECTOR as usize);
        out.extend_from_slice(b"EFI PART");
        out.extend_from_slice(&0x0001_0000u32.to_le_bytes());
        out.extend_from_slice(&92u32.to_le_bytes());
        out.extend_from_slice(&header_crc.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for value in [fields.current, fields.backup, 34, fields.last_usable] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&fields.disk);
        out.extend_from_slice(&fields.entries_lba.to_le_bytes());
        for value in [ENTRIES, ENTRY_BYTES, fields.entries_crc] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out
    };
    let mut out = pack(crc32fast::hash(&pack(0)));
    out.resize(SECTOR as usize, 0);
    out
}

fn protective_mbr(sectors: u64) -> Vec<u8> {
    let mut mbr = vec![0u8; SECTOR as usize];
    mbr[446..454].copy_from_slice(&[0, 0x00, 0x02, 0x00, 0xEE, 0xFF, 0xFF, 0xFF]);
    mbr[454..458].copy_from_slice(&1u32.to_le_bytes());
    let count = u32::try_from((sectors - 1).min(0xFFFF_FFFF)).unwrap_or(u32::MAX);
    mbr[458..462].copy_from_slice(&count.to_le_bytes());
    mbr[510] = 0x55;
    mbr[511] = 0xAA;
    mbr
}

/// Writes the MBR and both GPT copies of a disk of `size` bytes.
pub fn write_tables<D: Write + Seek>(
    disk: &mut D,
    partitions: &[Partition],
    size: u64,
    seed: &str,
) -> io::Result<()> {
    let sectors = size / SECTOR;
    let last = sectors - 1;
    let disk_guid = uuid5_le(seed);
    let table = entries(partitions, seed);
    let entries_crc = crc32fast::hash(&table);
    let last_usable = last - ENTRY_SECTORS - 1;
    disk.seek(SeekFrom::Start(0))?;
    disk.write_all(&protective_mbr(sectors))?;
    disk.write_all(&header(&Header {
        current: 1,
        backup: last,
        entries_lba: 2,
        last_usable,
        disk: disk_guid,
        entries_crc,
    }))?;
    disk.write_all(&table)?;
    disk.seek(SeekFrom::Start((last - ENTRY_SECTORS) * SECTOR))?;
    disk.write_all(&table)?;
    disk.write_all(&header(&Header {
        current: last,
        backup: 1,
        entries_lba: last - ENTRY_SECTORS,
        last_usable,
        disk: disk_guid,
        entries_crc,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid5_matches_python() {
        // uuid.uuid5(uuid.NAMESPACE_URL, "luzarix-os").bytes_le, computed once with CPython 3.12.
        let hex: String = uuid5_le("luzarix-os")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(hex, "52823bb6c7d44456a43ec4d58e189938");
        assert_eq!(
            to_le(LINUX_DATA),
            [
                0xaf, 0x3d, 0xc6, 0x0f, 0x83, 0x84, 0x72, 0x47, 0x8e, 0x79, 0x3d, 0x69, 0xd8, 0x47,
                0x7d, 0xe4
            ]
        );
    }

    #[test]
    fn layout_aligns_to_one_mebibyte() {
        let mut parts = vec![Partition::empty("a", 1), Partition::empty("b", ALIGN + 1)];
        let size = layout(&mut parts);
        assert_eq!(parts[0].first_lba, ALIGN / SECTOR);
        assert_eq!(parts[1].first_lba, 2 * ALIGN / SECTOR);
        assert_eq!(parts[1].size, 2 * ALIGN);
        assert_eq!(size, 5 * ALIGN);
    }
}
