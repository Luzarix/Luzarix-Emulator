// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A base and system images made by hand.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::partitions;
use crate::raw::RawImage;
use crate::system::*;
use crate::testing::{self, Dir, Item, file};

pub(super) const PROPS: &str = "ro.system.build.version.sdk=37\nro.system.build.version.release=17\n\
                     ro.system.build.id=CP2A\nro.debuggable=1\n";
pub(super) const FEATURES: [&str; 5] = [
    "layers",
    "layer_setup",
    "root_switch",
    "guest_vulkan",
    "camera_source",
];

pub(super) fn elf(machine: u8) -> Item {
    let mut head = b"\x7fELF".to_vec();
    head.resize(64, 0);
    head[18] = machine;
    Item::File(head)
}

/// A Generic System Image as the checks see one; `change` alters it.
pub(super) fn gsi(change: &dyn Fn(&mut BTreeMap<&'static str, Item>)) -> Vec<u8> {
    let mut items = BTreeMap::from([
        ("system/build.prop", file(PROPS)),
        ("system/bin/init", elf(62)),
        ("system/etc/selinux/mapping/202604.cil", file("")),
        ("system/etc/selinux/mapping/202604.compat.cil", file("")),
        ("system/etc/selinux/mapping/202504.cil", file("")),
        ("system/etc/vintf/compatibility_matrix.202604.xml", file("")),
        ("system/etc/vintf/compatibility_matrix.device.xml", file("")),
        ("system/product/etc/build.prop", file("")),
        ("system/system_ext/etc/build.prop", file("")),
        ("vendor", Item::Folder),
        ("system_dlkm", Item::Folder),
        ("metadata", Item::Folder),
    ]);
    change(&mut items);
    testing::ext4(&items.into_iter().collect::<Vec<_>>())
}

/// A base in `<dir>/base` and an empty folder of images in `<dir>/images`.
pub(super) fn base(dir: &Dir) -> PathBuf {
    let base = dir.0.join("base");
    fs::create_dir_all(base.join("img")).unwrap();
    fs::create_dir_all(dir.0.join("images")).unwrap();
    let vendor = testing::erofs(
        &dir.0,
        &[
            (
                "build.prop",
                "ro.vendor.build.version.sdk=37\nro.vendor.build.version.release=17\n",
            ),
            ("etc/selinux/plat_sepolicy_vers.txt", "202604\n"),
            (
                "etc/vintf/manifest.xml",
                "<manifest type=\"device\" target-level=\"202604\">",
            ),
            ("etc/init/luzarix-vulkan.rc", "#"),
            ("etc/init/luzarix-camera.rc", "#"),
        ],
    );
    let product = testing::erofs(
        &dir.0,
        &[
            ("bin/luzarix-agentd", "agent"),
            ("etc/init/luzarix-agent.rc", "#"),
            ("etc/init/luzarix-root.rc", "#"),
        ],
    );
    let modules = vec![7u8; 8192];
    let disk = testing::disk(&[
        ("system_a", &[&modules]),
        ("system_b", &[&modules]),
        ("product_a", &[&product]),
        ("vendor_a", &[&vendor]),
        ("system_dlkm_a", &[&modules]),
    ]);
    fs::write(base.join("img/super.img"), disk).unwrap();
    for name in REQUIRED_IMAGES.iter().filter(|name| **name != "super") {
        fs::write(base.join(format!("img/{name}.img")), name).unwrap();
    }
    for name in RUNTIME_FILES {
        fs::write(base.join(name), name).unwrap();
    }
    fs::write(
        base.join(BOOTCONFIG),
        "androidboot.vbmeta.digest = \"ab\"\nx = \"1\"\n",
    )
    .unwrap();
    fs::write(base.join(WALLPAPERS), r#"{"variants":["aurora"]}"#).unwrap();
    base
}

pub(super) fn run(dir: &Dir, source: &Path, id: Option<&str>) -> Result<Imported, Refused> {
    let features = FEATURES.map(String::from);
    let (base, images) = (dir.0.join("base"), dir.0.join("images"));
    let base = Base {
        id: "ours",
        version: "2026.12.24",
        dir: &base,
        features: &features,
    };
    let target = Target {
        images_dir: &images,
        id,
        room: &|_| Ok(()),
    };
    import(source, &base, &target, &mut |_, percent| {
        assert!(percent <= 100)
    })
}

pub(super) fn given(dir: &Dir, data: &[u8]) -> PathBuf {
    let path = dir.0.join("system.img");
    fs::write(&path, data).unwrap();
    path
}

pub(super) fn json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The content of the partitions of the result, by name.
pub(super) fn contents(super_img: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut image = RawImage::open(super_img).unwrap();
    let all = partitions::read(&mut image).unwrap();
    let read = |p: &partitions::Partition| {
        let mut data = vec![0u8; p.bytes() as usize];
        p.read_at(&mut image, 0, &mut data).unwrap();
        (p.name.clone(), data)
    };
    all.iter().map(read).collect()
}
