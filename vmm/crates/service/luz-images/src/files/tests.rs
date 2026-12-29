// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the reader of ext4 and erofs, with small file systems made by hand, sound and damaged.

use std::fs;

use super::*;
use crate::testing::{self, Item, dir, file};

fn opened(path: &std::path::Path, data: &[u8]) -> RawImage {
    fs::write(path, data).unwrap();
    RawImage::open(path).unwrap()
}

/// What a check reads of a system: any error is fine, a panic or an endless loop is not.
fn read_all(image: &mut RawImage) {
    let whole = Partition::alone("system", image);
    let Ok(mut files) = Files::open(image, &whole) else {
        return;
    };
    let _ = files.list("system/etc");
    let _ = files.look("system/product");
    let _ = files.read("system/build.prop", 1 << 20);
    let _ = files.start("system/bin/init", 20);
}

fn small() -> Vec<u8> {
    let long: Vec<u8> = (0..20_000u32).map(|n| (n % 251) as u8).collect();
    testing::ext4(&[
        ("system/build.prop", file("ro.x=1\n")),
        ("system/bin/init", Item::File(long)),
        ("system/etc/hosts", file("")),
        ("system/product", Item::Link("/product")),
        ("vendor", Item::Folder),
    ])
}

#[test]
fn files_and_folders_of_ext4_are_read() {
    let dir = dir("ext4");
    let mut image = opened(&dir.0.join("a.img"), &small());
    let whole = Partition::alone("system", &image);
    let mut files = Files::open(&mut image, &whole).unwrap();
    assert_eq!(files.bytes(), whole.bytes());
    let text = files.read("system/build.prop", 100).unwrap();
    assert_eq!(text.unwrap(), b"ro.x=1\n");
    let long = files.read("system/bin/init", 1 << 20).unwrap().unwrap();
    assert_eq!((long.len(), long[19_999]), (20_000, (19_999 % 251) as u8));
    assert_eq!(
        files.start("system/bin/init", 3).unwrap().unwrap(),
        [0, 1, 2]
    );
    assert_eq!(files.read("system/etc/hosts", 9).unwrap().unwrap(), b"");
    assert!(files.read("system/bin/init", 100).is_err(), "larger");
    assert_eq!(files.look("system/product").unwrap(), Some(Kind::Link));
    assert_eq!(files.look("system/product/x").unwrap(), None);
    assert_eq!(files.look("system/nothing").unwrap(), None);
    assert_eq!(files.read("vendor", 9).unwrap(), None);
    let root = files.list("").unwrap();
    assert_eq!(root, [("system".into(), true), ("vendor".into(), true)]);
}

#[test]
fn an_ext4_that_android_cannot_mount_is_refused() {
    let dir = dir("ext4-kinds");
    for (at, value, why) in [
        (96, 0x46u8, "closed properly"),
        (96, 0x52, "does not read"),
        (24, 4, "4 KiB pages"),
        (88, 0, "damaged"),
        (56, 0, "neither"),
    ] {
        let mut data = small();
        data[1024 + at] = value;
        if at == 88 {
            data[1024 + 89] = 0;
        }
        let mut image = opened(&dir.0.join("a.img"), &data);
        let whole = Partition::alone("system", &image);
        let error = Files::open(&mut image, &whole).err().unwrap().to_string();
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn damaged_file_systems_are_errors() {
    let dir = dir("files-damaged");
    let path = dir.0.join("a.img");
    let erofs = testing::erofs(
        &dir.0,
        &[("system/build.prop", "a=1"), ("system/bin/init", "x")],
    );
    let ext4 = small();
    let places = |all: &[u8]| -> Vec<usize> {
        // The superblock, the descriptors, and every filled byte of the first half.
        let filled = (0..all.len() / 2).filter(|at| all[*at] != 0);
        (1024..1160).chain(4096..4160).chain(filled).collect()
    };
    for good in [&ext4, &erofs] {
        for (n, at) in places(good).into_iter().enumerate() {
            let mut data = good.clone();
            data[at] = [0xFF, 0x7F, !data[at]][n % 3];
            read_all(&mut opened(&path, &data));
        }
        for cut in [2048, 5000, good.len() / 2, good.len() - 4096] {
            read_all(&mut opened(&path, &good[..cut]));
        }
    }
}

#[test]
fn a_tree_that_leads_to_itself_ends() {
    let dir = dir("ext4-loop");
    let mut data = small();
    // The file's tree names its own block as the one below, which says it is a level above nothing.
    let leaf = data
        .chunks(4096)
        .position(|block| block[..8] == [0x0A, 0xF3, 5, 0, 0x54, 1, 0, 0])
        .unwrap();
    let mut block = vec![0u8; 4096];
    block[..8].copy_from_slice(&[0x0A, 0xF3, 0x54, 1, 0x54, 1, 5, 0]);
    for entry in block.as_chunks_mut::<12>().0.iter_mut().skip(1) {
        entry[4..8].copy_from_slice(&(leaf as u32).to_le_bytes());
    }
    data[leaf * 4096..(leaf + 1) * 4096].copy_from_slice(&block);
    read_all(&mut opened(&dir.0.join("a.img"), &data));
}
