// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Reading the tables: nothing of an image is believed before its sums and sizes are checked.

use std::io;

use super::*;
use crate::raw::{RawImage, invalid, u16_at, u32_at, u64_at};

fn text(raw: &[u8]) -> String {
    let name = raw.split(|byte| *byte == 0).next().unwrap_or_default();
    String::from_utf8_lossy(name).into_owned()
}

/// The first sums and sizes of `image`: `(metadata_max, slots, block)`.
fn geometry(image: &mut RawImage) -> io::Result<(u32, u32, u32)> {
    let mut raw = [0u8; GEOMETRY_BYTES];
    image.read_at(RESERVED, &mut raw)?;
    if u32_at(&raw, 0) != GEOMETRY_MAGIC || u32_at(&raw, 4) as usize != GEOMETRY_BYTES {
        return Err(invalid("no table of logical partitions"));
    }
    if sum(&[&raw[..8], &[0; 32], &raw[40..]]) != raw[8..40] {
        return Err(invalid("a damaged table of partitions (geometry)"));
    }
    let (metadata_max, slots, block) = (u32_at(&raw, 40), u32_at(&raw, 44), u32_at(&raw, 48));
    let sound = metadata_max.is_multiple_of(SECTOR as u32)
        && (LONG_HEADER as u32..=METADATA_MAX).contains(&metadata_max)
        && (1..=SLOTS_MAX).contains(&slots)
        && block == 4096;
    if !sound {
        return Err(invalid("a table of partitions of unknown sizes"));
    }
    Ok((metadata_max, slots, block))
}

impl Tables {
    /// The tables of the first slot, which the board starts.
    pub fn read(image: &mut RawImage) -> io::Result<Tables> {
        let (metadata_max, slots, block) = geometry(image)?;
        let mut header = [0u8; LONG_HEADER];
        image.read_at(METADATA, &mut header)?;
        let size = u32_at(&header, 8) as usize;
        let known = u32_at(&header, 0) == HEADER_MAGIC && u16_at(&header, 4) == MAJOR;
        if !known || ![SHORT_HEADER, LONG_HEADER].contains(&size) {
            return Err(invalid("tables of partitions of an unknown version"));
        }
        let header = &header[..size];
        if sum(&[&header[..12], &[0; 32], &header[44..]]) != header[12..44] {
            return Err(invalid("a damaged table of partitions (header)"));
        }
        let tables_size = u32_at(header, 44);
        if tables_size > metadata_max - size as u32 {
            return Err(invalid("a table of partitions that is too large"));
        }
        let mut tables = vec![0u8; tables_size as usize];
        image.read_at(METADATA + size as u64, &mut tables)?;
        if sum(&[&tables]) != header[48..80] {
            return Err(invalid("a damaged table of partitions"));
        }
        let entries = |table: usize| rows(header, &tables, table);
        let extents: Vec<Extent> = entries(1)?.map(extent).collect();
        let groups: Vec<Group> = entries(2)?.map(group).collect();
        let devices: Vec<Device> = entries(3)?.map(device).collect();
        let far = |sectors: u64| sectors > SECTORS_MAX;
        if extents.iter().any(|e| far(e.sectors) || far(e.place))
            || devices
                .iter()
                .any(|d| far(d.first_sector) || far(d.bytes / SECTOR))
        {
            return Err(invalid("a partition outside any disk"));
        }
        let partitions = entries(0)?
            .map(|raw| partition(raw, &extents, groups.len()))
            .collect::<io::Result<_>>()?;
        Ok(Tables {
            minor: u16_at(header, 6),
            flags: if size > FLAGS {
                u32_at(header, FLAGS)
            } else {
                0
            },
            metadata_max,
            slots,
            block,
            partitions,
            devices,
            groups,
        })
    }
}

/// The entries of one table, by its descriptor: offset, number and size.
fn rows<'a>(
    header: &[u8],
    tables: &'a [u8],
    table: usize,
) -> io::Result<impl Iterator<Item = &'a [u8]>> {
    let at = DESCRIPTORS + table * 12;
    let (offset, count) = (u32_at(header, at) as usize, u32_at(header, at + 4) as usize);
    let size = u32_at(header, at + 8) as usize;
    let bytes = count.checked_mul(size);
    let end = bytes.and_then(|bytes| offset.checked_add(bytes));
    let found = end.and_then(|end| tables.get(offset..end));
    let found = found.filter(|_| size == ENTRY[table]);
    let found = found.ok_or_else(|| invalid("a table of partitions that does not fit"))?;
    Ok(found.chunks_exact(size))
}

fn extent(raw: &[u8]) -> Extent {
    Extent {
        sectors: u64_at(raw, 0),
        kind: u32_at(raw, 8),
        place: u64_at(raw, 12),
        device: u32_at(raw, 20),
    }
}

fn group(raw: &[u8]) -> Group {
    Group {
        name: text(&raw[..NAME]),
        flags: u32_at(raw, 36),
        bytes_max: u64_at(raw, 40),
    }
}

fn device(raw: &[u8]) -> Device {
    Device {
        first_sector: u64_at(raw, 0),
        alignment: u32_at(raw, 8),
        alignment_offset: u32_at(raw, 12),
        bytes: u64_at(raw, 16),
        name: text(&raw[24..60]),
        flags: u32_at(raw, 60),
    }
}

fn partition(raw: &[u8], extents: &[Extent], groups: usize) -> io::Result<Entry> {
    let (first, count) = (u32_at(raw, 40) as usize, u32_at(raw, 44) as usize);
    let own = first
        .checked_add(count)
        .and_then(|end| extents.get(first..end));
    let group = u32_at(raw, 48);
    let known = own.filter(|_| (group as usize) < groups);
    Ok(Entry {
        name: text(&raw[..NAME]),
        attributes: u32_at(raw, 36),
        group,
        extents: known
            .ok_or_else(|| invalid("a partition outside its tables"))?
            .to_vec(),
    })
}
