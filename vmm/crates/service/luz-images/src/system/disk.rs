// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `super.img` of the result: the logical partitions of the base with another `system`.

use std::path::Path;

use crate::partitions::{self, Partition};
use crate::raw::RawImage;
use crate::sparse::{BLOCK, SparseWriter};
use crate::tables::{Extent, LINEAR, SECTOR, Tables};

const STEP: usize = 1 << 20;
const SYSTEM: &str = "system";

/// Where the content of a partition of the result comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Origin {
    Base(Partition),
    System,
    /// The partition stays in the tables without content.
    Nothing,
}

/// The tables of the result, and what goes to each partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    tables: Tables,
    origins: Vec<Origin>,
}

/// `product` of `product_a`.
fn plain(name: &str) -> &str {
    name.strip_suffix("_a").unwrap_or(name)
}

fn megabytes(bytes: u64) -> u64 {
    bytes.div_ceil(1_000_000)
}

/// The base's partitions Android mounts besides `system`, without the ones in `without`: their plain names.
pub fn mounted(base: &Tables, without: &[&str]) -> Vec<String> {
    let filled = base.partitions.iter().filter(|p| !p.extents.is_empty());
    let names = filled.map(|p| plain(&p.name));
    names
        .filter(|name| !name.ends_with("_b") && *name != SYSTEM && !without.contains(name))
        .map(str::to_string)
        .collect()
}

/// The most a system image may take: what is left of its group, or of the disk, beside the other partitions.
pub fn room(base: &Tables, without: &[&str]) -> Result<u64, String> {
    let system = base.partitions.iter().find(|p| plain(&p.name) == SYSTEM);
    let system = system.ok_or("the base has no system partition")?;
    let stays = |name: &str| !name.ends_with("_b") && !without.contains(&plain(name));
    let others = base
        .partitions
        .iter()
        .filter(|p| **p != *system && stays(&p.name));
    let used = |group: Option<u32>| {
        let own = others
            .clone()
            .filter(|p| group.is_none_or(|g| p.group == g));
        own.fold(0u64, |all, p| all.saturating_add(p.bytes()))
    };
    let group = base.groups.get(system.group as usize);
    let most = group.map_or(0, |group| group.bytes_max);
    let disk = base.devices.first().map_or(0, |device| device.bytes);
    let left = disk.saturating_sub(used(None));
    Ok(match most {
        0 => left,
        most => left.min(most.saturating_sub(used(Some(system.group)))),
    })
}

impl Plan {
    /// The partitions of `base`: `system` becomes an image of `bytes`; `without` and the second slot, which no device
    /// here starts, lose their content.
    pub fn of(base: &Tables, bytes: u64, without: &[&str]) -> Result<Plan, String> {
        let most = room(base, without)?;
        if bytes > most {
            return Err(format!(
                "the system image takes {} MB, the base has room for {} MB",
                megabytes(bytes),
                megabytes(most)
            ));
        }
        let mut plan = Plan {
            tables: base.clone(),
            origins: Vec::new(),
        };
        for entry in &mut plan.tables.partitions {
            let name = plain(&entry.name);
            let origin = match name {
                SYSTEM => Origin::System,
                _ if name.ends_with("_b") || without.contains(&name) => Origin::Nothing,
                _ if entry.extents.is_empty() => Origin::Nothing,
                _ => Origin::Base(partitions::place(entry).map_err(|e| e.to_string())?),
            };
            let content = match &origin {
                Origin::System => bytes,
                Origin::Base(partition) => partition.bytes(),
                Origin::Nothing => 0,
            };
            entry.extents = Vec::from_iter((content > 0).then(|| Extent {
                sectors: content.div_ceil(BLOCK as u64) * (BLOCK as u64 / SECTOR),
                kind: LINEAR,
                place: 0,
                device: 0,
            }));
            plan.origins.push(origin);
        }
        plan.lay_out()?;
        Ok(plan)
    }

    /// Gives every partition its place, at the alignment of the base's disk.
    fn lay_out(&mut self) -> Result<(), String> {
        let [device] = self.tables.devices.as_slice() else {
            return Err("the base's partitions do not lie on one disk".into());
        };
        let step = u64::from(device.alignment).max(BLOCK as u64);
        let first = device.first_sector.checked_mul(SECTOR);
        let first = first.filter(|first| {
            first.is_multiple_of(BLOCK as u64) && step.is_multiple_of(BLOCK as u64)
        });
        let mut at = first
            .filter(|_| device.alignment_offset == 0 && device.bytes.is_multiple_of(BLOCK as u64))
            .ok_or("the disk of the base has an alignment this service does not write")?;
        for entry in &mut self.tables.partitions {
            for extent in &mut entry.extents {
                at = at.next_multiple_of(step);
                extent.place = at / SECTOR;
                at += extent.sectors * SECTOR;
            }
        }
        if at > device.bytes {
            return Err(format!(
                "the partitions take {} MB, the disk of the base has {} MB",
                megabytes(at),
                megabytes(device.bytes)
            ));
        }
        Ok(())
    }

    /// The content of all partitions, in bytes.
    pub fn bytes(&self) -> u64 {
        self.tables.partitions.iter().map(|p| p.bytes()).sum()
    }

    /// Writes the image; `copied` gets the bytes of each step.
    pub fn write(
        &self,
        base: &mut RawImage,
        system: &mut RawImage,
        target: &Path,
        copied: &mut dyn FnMut(u64),
    ) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("super.img: {e}");
        let mut out = SparseWriter::create(target).map_err(failed)?;
        let start = self.tables.render().map_err(failed)?;
        out.write(&start).map_err(failed)?;
        let whole = Partition::alone(SYSTEM, system);
        for (entry, origin) in self.tables.partitions.iter().zip(&self.origins) {
            let Some(extent) = entry.extents.first() else {
                continue;
            };
            out.skip_to(extent.place * SECTOR).map_err(failed)?;
            let result = match origin {
                Origin::Base(partition) => copy(partition, base, &mut out, copied),
                Origin::System => copy(&whole, system, &mut out, copied),
                Origin::Nothing => Ok(()),
            };
            result.map_err(|e| format!("{}: {e}", entry.name))?;
        }
        let disk = self.tables.devices.first().map_or(0, |device| device.bytes);
        out.skip_to(disk).map_err(failed)?;
        out.finish().map_err(failed)
    }
}

/// Copies a partition whole; its last block is filled up with zeros.
fn copy(
    partition: &Partition,
    image: &mut RawImage,
    out: &mut SparseWriter,
    copied: &mut dyn FnMut(u64),
) -> std::io::Result<()> {
    let bytes = partition.bytes();
    let mut buffer = vec![0u8; STEP];
    let mut at = 0u64;
    while at < bytes {
        let n = (bytes - at).min(STEP as u64) as usize;
        let filled = n.next_multiple_of(BLOCK);
        buffer[n..filled].fill(0);
        partition.read_at(image, at, &mut buffer[..n])?;
        out.write(&buffer[..filled])?;
        at += n as u64;
        copied(n as u64);
    }
    Ok(())
}
