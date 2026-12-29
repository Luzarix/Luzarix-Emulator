// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the erofs writer.

use super::tree::{assign_nids, folder_blocks, scan};
use super::*;
use std::fs;

fn tree(root: &Path) {
    fs::create_dir_all(root.join("product/priv-app/App")).unwrap();
    fs::create_dir_all(root.join("product/etc")).unwrap();
    fs::write(root.join("product/priv-app/App/App.apk"), vec![7u8; 5000]).unwrap();
    fs::write(root.join("product/etc/empty.xml"), b"").unwrap();
}

#[test]
fn layout_is_aligned_and_named_in_order() {
    let dir = std::env::temp_dir().join(format!("luz-erofs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    tree(&dir.join("tree"));
    let image = dir.join("layer.img");
    let summary = build(&dir.join("tree"), &image, "u:object_r:system_file:s0").unwrap();
    assert_eq!((summary.files, summary.folders), (2, 5));
    let data = fs::read(&image).unwrap();
    assert_eq!(data.len() as u64 % BLOCK, 0);
    assert_eq!(
        u32::from_le_bytes(data[1024..1028].try_into().unwrap()),
        MAGIC
    );
    assert_eq!(
        u16::from_le_bytes(data[1038..1040].try_into().unwrap()),
        0,
        "root first"
    );
    let root = &data[BLOCK as usize..BLOCK as usize + 32];
    assert_eq!(
        u16::from_le_bytes(root[4..6].try_into().unwrap()),
        S_IFDIR | 0o755
    );
    let root_block = u32::from_le_bytes(root[16..20].try_into().unwrap()) as usize * BLOCK as usize;
    let first_name =
        u16::from_le_bytes(data[root_block + 8..root_block + 10].try_into().unwrap()) as usize;
    assert_eq!(first_name / DIRENT, 3, "., .. and product");
    assert_eq!(
        &data[root_block + first_name..root_block + first_name + 10],
        b"...product"
    );
    assert!(
        data.windows(26)
            .any(|w| w == b"u:object_r:system_file:s0\0")
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn many_entries_spread_over_blocks_in_order() {
    let dir = std::env::temp_dir().join(format!("luz-erofs-many-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("tree")).unwrap();
    for i in 0..400 {
        fs::write(
            dir.join("tree")
                .join(format!("file-{i:03}-with-a-longer-name.xml")),
            b"x",
        )
        .unwrap();
    }
    let mut nodes = scan(&dir.join("tree"), &Extras::default()).unwrap();
    assign_nids(&mut nodes, 84).unwrap();
    let blocks = folder_blocks(&nodes, 0);
    assert!(blocks.len() > 1 && blocks.iter().all(|b| b.len() <= BLOCK as usize));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_image_reads_back_as_the_tree_it_was_built_from() {
    let dir = std::env::temp_dir().join(format!("luz-erofs-read-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let source = dir.join("tree");
    tree(&source);
    // A folder with more entries than one block holds, and a file over one block.
    let many = source.join("product/overlay");
    fs::create_dir_all(&many).unwrap();
    for i in 0..300 {
        fs::write(
            many.join(format!("Overlay{i:03}WithALongerName.apk")),
            format!("{i}"),
        )
        .unwrap();
    }
    fs::write(
        source.join("product/etc/big.bin"),
        (0..20_000u32).map(|i| i as u8).collect::<Vec<_>>(),
    )
    .unwrap();
    let image = dir.join("layer.img");
    build(&source, &image, "u:object_r:system_file:s0").unwrap();
    let back = dir.join("back");
    assert_eq!(extract(&image, &back).unwrap(), 303);
    for relative in [
        "product/priv-app/App/App.apk",
        "product/etc/empty.xml",
        "product/etc/big.bin",
        "product/overlay/Overlay299WithALongerName.apk",
    ] {
        assert_eq!(
            fs::read(back.join(relative)).unwrap(),
            fs::read(source.join(relative)).unwrap(),
            "{relative}"
        );
    }
    assert_eq!(
        fs::read_dir(back.join("product/overlay")).unwrap().count(),
        300
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The inode of `path` in `image`, read as the kernel does.
fn inode_of(data: &[u8], path: &str) -> (u8, Vec<u8>) {
    let number = |at: usize, len: usize| {
        let bytes = &data[at..at + len];
        bytes
            .iter()
            .rev()
            .fold(0usize, |n, b| (n << 8) | usize::from(*b))
    };
    let start = |nid: usize| BLOCK as usize + nid * SLOT as usize;
    let mut found = (FT_DIR, start(number(1038, 2)));
    for name in path.split('/') {
        let folder = number(found.1 + 16, 4) * BLOCK as usize;
        let size = number(found.1 + 8, 4);
        let names = entries(&data[folder..folder + size]).unwrap();
        let (_, nid, kind) = names.into_iter().find(|(n, ..)| n == name).unwrap();
        found = (kind, start(nid as usize));
    }
    (found.0, data[found.1..found.1 + 32].to_vec())
}

#[test]
fn rights_owners_and_whiteouts_are_written() {
    let dir = std::env::temp_dir().join(format!("luz-erofs-extras-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let source = dir.join("tree");
    tree(&source);
    fs::create_dir_all(source.join("product/app")).unwrap();
    let access = Access {
        mode: 0o755,
        uid: 0,
        gid: 2000,
    };
    let extras = Extras {
        access: [("product/etc/empty.xml".to_string(), access)].into(),
        removed: ["product/app/Calendar".to_string()].into(),
    };
    let image = dir.join("layer.img");
    let label = "u:object_r:system_file:s0";
    let mut written = 0;
    build_with(&source, &image, label, &extras, &mut |bytes, total| {
        written += bytes;
        total == 5000
    })
    .unwrap();
    assert_eq!(written, 5000);
    let data = fs::read(&image).unwrap();
    let half = |bytes: &[u8], at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let (kind, tool) = inode_of(&data, "product/etc/empty.xml");
    assert_eq!((kind, half(&tool, 4)), (FT_REG, S_IFREG | 0o755));
    assert_eq!((half(&tool, 24), half(&tool, 26)), (0, 2000));
    let (kind, gone) = inode_of(&data, "product/app/Calendar");
    assert_eq!((kind, half(&gone, 4)), (FT_CHRDEV, S_IFCHR));
    assert_eq!(gone[8..12], [0; 4], "no size");
    assert_eq!(gone[16..20], [0; 4], "device 0/0");
    let (_, plain) = inode_of(&data, "product/priv-app/App/App.apk");
    assert_eq!((half(&plain, 4), half(&plain, 26)), (S_IFREG | 0o644, 0));

    let stopped = build_with(&source, &image, label, &extras, &mut |_, _| false);
    assert_eq!(stopped.unwrap_err().kind(), io::ErrorKind::Interrupted);
    for path in ["product/none/x", "product/etc/empty.xml"] {
        let wrong = Extras {
            removed: [path.to_string()].into(),
            ..Extras::default()
        };
        let result = build_with(&source, &image, label, &wrong, &mut |_, _| true);
        assert!(result.is_err(), "{path}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn other_images_are_refused() {
    let dir = std::env::temp_dir().join(format!("luz-erofs-other-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let image = dir.join("x.img");
    fs::write(&image, vec![0u8; 8192]).unwrap();
    assert!(extract(&image, &dir.join("out")).is_err());
    let _ = fs::remove_dir_all(&dir);
}
