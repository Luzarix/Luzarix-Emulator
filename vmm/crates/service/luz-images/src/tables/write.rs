// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Writing the tables, as `lpmake` does.

use std::io;

use super::*;
use crate::raw::invalid;

impl Tables {
    /// The start of an image with these tables: both geometries, and every slot's metadata twice.
    pub fn render(&self) -> io::Result<Vec<u8>> {
        let metadata = self.metadata()?;
        let room = self.metadata_max as usize;
        if metadata.len() > room {
            return Err(invalid("too many partitions for the image's tables"));
        }
        let mut out = vec![0u8; RESERVED as usize];
        for _ in 0..2 {
            let start = out.len();
            out.extend(self.geometry());
            out.resize(start + GEOMETRY as usize, 0);
        }
        for _ in 0..2 * self.slots {
            let start = out.len();
            out.extend(&metadata);
            out.resize(start + room, 0);
        }
        Ok(out)
    }

    fn geometry(&self) -> Vec<u8> {
        let mut head = GEOMETRY_MAGIC.to_le_bytes().to_vec();
        head.extend((GEOMETRY_BYTES as u32).to_le_bytes());
        let tail: Vec<u8> = [self.metadata_max, self.slots, self.block]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        let sum = sum(&[&head, &[0; 32], &tail]);
        [head, sum.to_vec(), tail].concat()
    }

    fn metadata(&self) -> io::Result<Vec<u8>> {
        let mut rows: [Vec<u8>; 4] = Default::default();
        let mut first = 0u32;
        for entry in &self.partitions {
            rows[0].extend(name(&entry.name)?);
            let count = entry.extents.len() as u32;
            for value in [entry.attributes, first, count, entry.group] {
                rows[0].extend(value.to_le_bytes());
            }
            first += count;
            entry
                .extents
                .iter()
                .for_each(|extent| rows[1].extend(extent_row(extent)));
        }
        for group in &self.groups {
            rows[2].extend(name(&group.name)?);
            rows[2].extend(group.flags.to_le_bytes());
            rows[2].extend(group.bytes_max.to_le_bytes());
        }
        for device in &self.devices {
            rows[3].extend(device.first_sector.to_le_bytes());
            rows[3].extend(device.alignment.to_le_bytes());
            rows[3].extend(device.alignment_offset.to_le_bytes());
            rows[3].extend(device.bytes.to_le_bytes());
            rows[3].extend(name(&device.name)?);
            rows[3].extend(device.flags.to_le_bytes());
        }
        Ok([self.header(&rows), rows.concat()].concat())
    }

    fn header(&self, rows: &[Vec<u8>; 4]) -> Vec<u8> {
        let long = self.minor >= 2;
        let mut header = vec![0u8; if long { LONG_HEADER } else { SHORT_HEADER }];
        let size = header.len() as u32;
        let mut put = |at: usize, value: &[u8]| header[at..at + value.len()].copy_from_slice(value);
        put(0, &HEADER_MAGIC.to_le_bytes());
        put(4, &MAJOR.to_le_bytes());
        put(6, &self.minor.to_le_bytes());
        put(8, &size.to_le_bytes());
        let tables: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
        let mut offset = 0u32;
        for (table, bytes) in ENTRY.iter().enumerate() {
            let at = DESCRIPTORS + table * 12;
            put(at, &offset.to_le_bytes());
            let count = (rows[table].len() / bytes) as u32;
            put(at + 4, &count.to_le_bytes());
            put(at + 8, &(*bytes as u32).to_le_bytes());
            offset += rows[table].len() as u32;
        }
        put(44, &offset.to_le_bytes());
        put(48, &sum(&tables));
        if long {
            put(FLAGS, &self.flags.to_le_bytes());
        }
        let own = sum(&[&header]);
        header[12..44].copy_from_slice(&own);
        header
    }
}

fn extent_row(extent: &Extent) -> Vec<u8> {
    let mut raw = extent.sectors.to_le_bytes().to_vec();
    raw.extend(extent.kind.to_le_bytes());
    raw.extend(extent.place.to_le_bytes());
    raw.extend(extent.device.to_le_bytes());
    raw
}

fn name(name: &str) -> io::Result<[u8; NAME]> {
    let mut raw = [0u8; NAME];
    let room = raw.get_mut(..name.len()).filter(|_| name.len() < NAME);
    room.ok_or_else(|| invalid("a name of a partition that is too long"))?
        .copy_from_slice(name.as_bytes());
    Ok(raw)
}
