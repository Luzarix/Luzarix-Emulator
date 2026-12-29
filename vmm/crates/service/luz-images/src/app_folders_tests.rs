// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the reader of an image's apps, with a small `super.img` made by hand.

use std::fs;

use super::*;
use crate::sparse::SparseWriter;
use crate::testing::{self, Dir, dir};

/// A raw image with the partition `product_a` in two pieces and an empty `system_ext_a`.
fn raw(dir: &Dir, apps: &[&str]) -> Vec<u8> {
    let files: Vec<String> = apps.iter().map(|app| format!("{app}/base.apk")).collect();
    let mut items: Vec<(&str, &str)> = files.iter().map(|path| (path.as_str(), "")).collect();
    items.extend([("app/readme.txt", "not an app"), ("etc/x", "")]);
    let product = testing::erofs(&dir.0, &items);
    let (first, rest) = product.split_at(4096);
    testing::disk(&[("product_a", &[first, rest]), ("system_ext_a", &[])])
}

#[test]
fn apps_of_a_raw_and_a_sparse_image_are_found() {
    let dir = dir("apps");
    let raw = raw(&dir, &["app/Music", "app/Calendar", "priv-app/Dialer"]);
    let path = dir.0.join("img/super.img");
    for sparse in [false, true] {
        fs::write(&path, &raw).unwrap();
        if sparse {
            let mut out = SparseWriter::create(&path).unwrap();
            out.write(&raw).unwrap();
            out.finish().unwrap();
            assert!(fs::metadata(&path).unwrap().len() < 1 << 20);
        }
        assert_eq!(
            app_folders(&dir.0).unwrap(),
            [
                "product/app/Calendar",
                "product/app/Music",
                "product/priv-app/Dialer"
            ]
        );
    }
}

#[test]
fn a_broken_image_is_refused() {
    let dir = dir("broken");
    assert!(app_folders(&dir.0).is_err(), "no file");
    let good = raw(&dir, &["app/Music"]);
    let path = dir.0.join("img/super.img");
    let mut out = SparseWriter::create(&path).unwrap();
    out.write(&good).unwrap();
    out.finish().unwrap();
    let sparse = fs::read(&path).unwrap();
    // Every byte of the tables: their sums tell. Every byte of the headers of the sparse format and of the first blocks
    // of the file system: an error or a list, never a panic.
    let short = &good[..3 << 20];
    for place in (0x1000..0x1034).chain(0x3000..0x3238) {
        let mut image = short.to_vec();
        image[place] = !image[place];
        fs::write(&path, &image).unwrap();
        assert!(app_folders(&dir.0).is_err(), "{place:#x}");
    }
    let files = (0x10_0400..0x10_0480).chain(0x20_0000..0x20_0200);
    let cases = files.map(|place| (short, place));
    for (image, place) in cases.chain((0..64).map(|place| (&sparse[..], place))) {
        let mut image = image.to_vec();
        image[place] = !image[place];
        fs::write(&path, &image).unwrap();
        let _ = app_folders(&dir.0);
    }
    fs::write(&path, &good[..0x9000]).unwrap();
    assert!(app_folders(&dir.0).is_err(), "cut off");
}
