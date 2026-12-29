// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The file a user gives as a system image: the image itself, or packed in `gz` or in a `zip` (what Google's CI gives).

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use flate2::read::MultiGzDecoder;
use zip::ZipArchive;

const STEP: usize = 1 << 20;
const ENTRY: &str = "system.img";
/// Files of a whole build, which needs no base.
const WHOLE: [&str; 2] = ["super.img", "vendor_boot.img"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packed {
    Plain,
    Gz,
    Zip,
}

impl Packed {
    /// By the first bytes, not by the name.
    pub fn of(path: &Path) -> Result<Packed, String> {
        if path.is_dir() {
            return Err(
                "a folder is a whole build, which needs no base; a system image is one file".into(),
            );
        }
        let mut head = [0u8; 6];
        let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let read = file.read_exact(&mut head);
        read.map_err(|_| "the file is too short for a system image")?;
        match head {
            [0x1F, 0x8B, ..] => Ok(Packed::Gz),
            [b'P', b'K', 3 | 5, ..] => Ok(Packed::Zip),
            [0xFD, b'7', b'z', b'X', b'Z', 0] => {
                Err("the file is packed with xz: unpack it first (`xz -d`, 7-Zip)".into())
            }
            [0x28, 0xB5, 0x2F, 0xFD, ..] => {
                Err("the file is packed with zstd: unpack it first (`zstd -d`, 7-Zip)".into())
            }
            [b'7', b'z', 0xBC, 0xAF, ..] => {
                Err("the file is a 7z archive: unpack it first (7-Zip)".into())
            }
            _ => Ok(Packed::Plain),
        }
    }

    /// Writes the system image of the file at `path` to `target`, at most `most` bytes of it; `read` gets the
    /// percentage of the file that is unpacked.
    pub fn unpack(
        self,
        path: &Path,
        target: &Path,
        most: u64,
        read: &mut dyn FnMut(u8),
    ) -> Result<(), String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let all = file.metadata().map_or(0, |m| m.len());
        let mut out = File::create(target).map_err(|e| e.to_string())?;
        if self != Packed::Zip {
            let mut counted = Counted { file, read: 0 };
            let mut unpacked = MultiGzDecoder::new(&mut counted);
            return copy(&mut unpacked, &mut out, most, &mut |stream, _| {
                read(percent(stream.get_ref().read, all));
            });
        }
        let mut archive = ZipArchive::new(file).map_err(|e| format!("a damaged zip: {e}"))?;
        if WHOLE
            .iter()
            .any(|name| archive.index_for_name(name).is_some())
        {
            return Err("the archive is a whole build, which needs no base".into());
        }
        let mut entry = archive
            .by_name(ENTRY)
            .map_err(|_| format!("the archive has no {ENTRY} at its top"))?;
        let bytes = entry.size();
        copy(&mut entry, &mut out, most, &mut |_, written| {
            read(percent(written, bytes));
        })
    }
}

fn percent(part: u64, all: u64) -> u8 {
    (part.saturating_mul(100) / all.max(1)).min(100) as u8
}

/// How far a packed file is read.
struct Counted {
    file: File,
    read: u64,
}

impl Read for Counted {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(out)?;
        self.read += n as u64;
        Ok(n)
    }
}

/// Copies `from` to its end; a file that unpacks to more than `most` bytes is no system image.
fn copy<R: Read>(
    from: &mut R,
    out: &mut File,
    most: u64,
    copied: &mut dyn FnMut(&R, u64),
) -> Result<(), String> {
    let mut buffer = vec![0u8; STEP];
    let mut written = 0u64;
    loop {
        let n = from.read(&mut buffer);
        let n = n.map_err(|e| format!("the file cannot be unpacked: {e}"))?;
        if n == 0 {
            return Ok(());
        }
        written += n as u64;
        if written > most {
            return Err(format!(
                "the system image unpacks to more than the {} MB the base has room for",
                most / 1_000_000
            ));
        }
        out.write_all(&buffer[..n]).map_err(|e| e.to_string())?;
        copied(from, written);
    }
}
