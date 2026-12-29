// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Reading back an image this writer made (compact inodes, flat plain data): a layer's tree for a refresh. Images
//! of other layouts are refused.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use super::{
    BLOCK, DIRENT, FT_DIR, FT_REG, MAGIC, NAME_MAX, S_IFDIR, S_IFREG, SLOT, SUPERBLOCK_OFFSET,
    invalid,
};

const S_IFMT: u16 = 0o170_000;

struct Image {
    file: File,
    meta_blkaddr: u64,
}

struct Inode {
    mode: u16,
    size: u64,
    blkaddr: u64,
}

impl Image {
    fn open(path: &Path) -> io::Result<(Image, u64)> {
        let mut file = File::open(path)?;
        let mut sb = [0u8; 128];
        file.seek(SeekFrom::Start(SUPERBLOCK_OFFSET))?;
        file.read_exact(&mut sb)?;
        let magic = u32::from_le_bytes(sb[0..4].try_into().unwrap_or_default());
        if magic != MAGIC || sb[12] != 12 {
            return Err(invalid(format!(
                "{}: not an erofs image with 4 KiB blocks",
                path.display()
            )));
        }
        let root = u64::from(u16::from_le_bytes([sb[14], sb[15]]));
        let meta_blkaddr = u64::from(u32::from_le_bytes(
            sb[40..44].try_into().unwrap_or_default(),
        ));
        Ok((Image { file, meta_blkaddr }, root))
    }

    fn inode(&mut self, nid: u64) -> io::Result<Inode> {
        let mut raw = [0u8; 32];
        self.file
            .seek(SeekFrom::Start(self.meta_blkaddr * BLOCK + nid * SLOT))?;
        self.file.read_exact(&mut raw)?;
        let format = u16::from_le_bytes([raw[0], raw[1]]);
        if format != 0 {
            return Err(invalid(format!(
                "inode {nid}: not a compact flat inode (format {format})"
            )));
        }
        Ok(Inode {
            mode: u16::from_le_bytes([raw[4], raw[5]]),
            size: u64::from(u32::from_le_bytes(
                raw[8..12].try_into().unwrap_or_default(),
            )),
            blkaddr: u64::from(u32::from_le_bytes(
                raw[16..20].try_into().unwrap_or_default(),
            )),
        })
    }

    fn data(&mut self, inode: &Inode) -> io::Result<Vec<u8>> {
        let mut data = vec![0u8; inode.size as usize];
        self.file.seek(SeekFrom::Start(inode.blkaddr * BLOCK))?;
        self.file.read_exact(&mut data)?;
        Ok(data)
    }

    fn copy(&mut self, inode: &Inode, target: &Path) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(inode.blkaddr * BLOCK))?;
        let mut out = File::create(target)?;
        let copied = io::copy(&mut (&mut self.file).take(inode.size), &mut out)?;
        if copied != inode.size {
            return Err(invalid(format!(
                "{}: the image ends inside the file",
                target.display()
            )));
        }
        out.flush()
    }
}

/// `(name, nid, file type)` of a folder's data, `.` and `..` left out.
pub fn entries(data: &[u8]) -> io::Result<Vec<(String, u64, u8)>> {
    let mut found = Vec::new();
    for block in data.chunks(BLOCK as usize) {
        if block.len() < DIRENT {
            return Err(invalid("a folder block shorter than one entry".into()));
        }
        let count = usize::from(u16::from_le_bytes([block[8], block[9]])) / DIRENT;
        if count * DIRENT > block.len() {
            return Err(invalid("a folder block with more entries than fit".into()));
        }
        for i in 0..count {
            let at = i * DIRENT;
            let start = usize::from(u16::from_le_bytes([block[at + 8], block[at + 9]]));
            let end = if i + 1 < count {
                usize::from(u16::from_le_bytes([block[at + 20], block[at + 21]]))
            } else {
                let rest = block.get(start..).unwrap_or_default();
                rest.iter()
                    .position(|&b| b == 0)
                    .map_or(block.len(), |p| start + p)
            };
            let name = block
                .get(start..end)
                .ok_or_else(|| invalid("a folder entry outside its block".into()))?;
            let name = String::from_utf8(name.to_vec())
                .map_err(|_| invalid("a name that is not UTF-8".into()))?;
            if name == "." || name == ".." {
                continue;
            }
            if name.is_empty() || name.len() > NAME_MAX || name.contains('/') || name.contains('\\')
            {
                return Err(invalid(format!("the name `{name}` cannot be a file name")));
            }
            let nid = u64::from_le_bytes(block[at..at + 8].try_into().unwrap_or_default());
            found.push((name, nid, block[at + 10]));
        }
    }
    Ok(found)
}

/// Writes the files and folders of `image` under `target` (created); returns the number of files.
pub fn extract(image: &Path, target: &Path) -> io::Result<u64> {
    let (mut reader, root) = Image::open(image)?;
    let mut files = 0;
    let mut queue = vec![(root, target.to_path_buf(), 0usize)];
    while let Some((nid, folder, depth)) = queue.pop() {
        if depth > 64 {
            return Err(invalid("folders nested deeper than 64".into()));
        }
        let inode = reader.inode(nid)?;
        if inode.mode & S_IFMT != S_IFDIR {
            return Err(invalid(format!("inode {nid} is not a folder")));
        }
        fs::create_dir_all(&folder)?;
        let data = reader.data(&inode)?;
        for (name, child, kind) in entries(&data)? {
            let path = folder.join(&name);
            match kind {
                FT_DIR => queue.push((child, path, depth + 1)),
                FT_REG => {
                    let file = reader.inode(child)?;
                    if file.mode & S_IFMT != S_IFREG {
                        return Err(invalid(format!(
                            "{name}: listed as a file, stored otherwise"
                        )));
                    }
                    reader.copy(&file, &path)?;
                    files += 1;
                }
                other => {
                    return Err(invalid(format!(
                        "{name}: file type {other} is not in layers"
                    )));
                }
            }
        }
    }
    Ok(files)
}
