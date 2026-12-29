// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of a system image over a base, with small images made by hand.

mod support;

use std::collections::BTreeMap;
use std::io::Write;

use support::{PROPS, base, contents, elf, given, gsi, json, run};

use super::*;
use crate::raw::RawImage;
use crate::tables::Tables;
use crate::testing::{Item, dir, disk as super_disk, file};

#[test]
fn a_generic_system_goes_over_the_board() {
    let dir = dir("system");
    let base = base(&dir);
    let before = contents(&base.join("img/super.img"));
    let system = gsi(&|_| {});
    let made = run(&dir, &given(&dir, &system), None).unwrap();
    assert_eq!(made.id, "android-17-x86_64-system");
    assert_eq!((made.android.as_str(), made.api_level), ("17", 37));

    let after = contents(&made.dir.join("img/super.img"));
    let names: Vec<&str> = after.keys().map(String::as_str).collect();
    assert_eq!(names, ["system_a", "system_dlkm_a", "vendor_a"]);
    assert_eq!(after["system_a"], system);
    assert_eq!(after["vendor_a"], before["vendor_a"]);
    assert_eq!(after["system_dlkm_a"], before["system_dlkm_a"]);
    let tables = |path: &Path| Tables::read(&mut RawImage::open(path).unwrap()).unwrap();
    let (old, new) = (
        tables(&base.join("img/super.img")),
        tables(&made.dir.join("img/super.img")),
    );
    assert_eq!((old.groups, old.devices), (new.groups, new.devices));
    assert_eq!(old.partitions.len(), new.partitions.len());
    let sparse = fs::metadata(made.dir.join("img/super.img")).unwrap().len();
    assert!(sparse < 2 << 20, "zeros take no room: {sparse}");

    let pack = json(&made.dir.join("pack.json"));
    assert_eq!(
        pack["android"]["features"],
        serde_json::json!(["guest_vulkan"])
    );
    assert_eq!(pack["made_of"]["base"], "ours");
    assert_eq!(pack["made_of"]["system"], "system.img");
    assert_eq!(pack["made_of"]["build"], "CP2A");
    let notes = pack["made_of"]["notes"].as_array().unwrap();
    assert!(notes.len() == 1 && notes[0].as_str().unwrap().contains("no clipboard"));
    let bootconfig = fs::read_to_string(made.dir.join(BOOTCONFIG)).unwrap();
    assert!(bootconfig.contains("size = \"256\"") && bootconfig.contains("x = \"1\""));
    assert_eq!(fs::read(made.dir.join("img/vbmeta.img")).unwrap()[123], 3);
    assert_eq!(fs::read(made.dir.join("kernel")).unwrap(), b"kernel");
    assert!(!made.dir.join(WALLPAPERS).exists());

    let again = run(&dir, &dir.0.join("system.img"), None).unwrap();
    assert_eq!(again.id, "android-17-x86_64-system-2");
    // The base is as it was, also after a result went away.
    fs::remove_dir_all(&made.dir).unwrap();
    assert_eq!(contents(&base.join("img/super.img")), before);
    assert_eq!(fs::read(base.join("kernel")).unwrap(), b"kernel");
    assert_eq!(fs::read(base.join("img/vbmeta.img")).unwrap(), b"vbmeta");
}

#[test]
fn a_system_without_a_product_keeps_the_one_of_the_base() {
    let dir = dir("system-plain");
    base(&dir);
    let system = gsi(&|items| {
        items.remove("system/product/etc/build.prop");
        items.remove("system/system_ext/etc/build.prop");
        items.insert("system/product", Item::Link("/product"));
        items.insert("system/build.prop", file(&PROPS.replace("ble=1", "ble=0")));
    });
    let made = run(&dir, &given(&dir, &system), Some("mine")).unwrap();
    assert_eq!(made.id, "mine");
    assert!(contents(&made.dir.join("img/super.img")).contains_key("product_a"));
    let pack = json(&made.dir.join("pack.json"));
    let features = pack["android"]["features"].as_array().unwrap();
    assert_eq!(features.len(), 6, "all of the base and the agent");
    assert_eq!(features[0], "agent");
    let notes = pack["made_of"]["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 3);
    assert!(notes[2].as_str().unwrap().contains("a build for users"));
    assert!(made.dir.join(WALLPAPERS).is_file());
}

#[test]
fn what_does_not_fit_is_refused_before_anything_is_written() {
    type Change = &'static dyn Fn(&mut BTreeMap<&'static str, Item>);
    let cases: [(Change, &str); 7] = [
        (
            &|items| drop(items.remove("system/build.prop")),
            "not a system partition",
        ),
        (
            &|items| drop(items.insert("system/bin/init", elf(183))),
            "the system is for arm64, the board needs x86_64",
        ),
        (
            &|items| {
                let older = PROPS.replace("37", "35").replace("=17", "=15");
                items.insert("system/build.prop", file(&older));
            },
            "this is Android 15: the emulator runs Android 17 and later",
        ),
        (
            &|items| drop(items.remove("system/etc/selinux/mapping/202604.cil")),
            "SELinux rules for vendor parts of 202504, the base needs 202604",
        ),
        (
            &|items| {
                items.remove("system/etc/vintf/compatibility_matrix.202604.xml");
            },
            "vendor interfaces of none, the base needs 202604",
        ),
        (
            &|items| drop(items.remove("system_dlkm")),
            "no place for /system_dlkm",
        ),
        (
            &|items| {
                let much = Item::File(vec![1; 33 << 20]);
                items.insert("system/much", much);
            },
            "the base has room for 34 MB",
        ),
    ];
    let dir = dir("system-refused");
    base(&dir);
    for (change, why) in cases {
        let source = given(&dir, &gsi(change));
        let Err(Refused::Image(error)) = run(&dir, &source, None) else {
            panic!("accepted: {why}");
        };
        assert!(error.contains(why), "{error}");
    }
    let whole = gsi(&|_| {});
    let source = given(&dir, &whole[..whole.len() - 4096]);
    let error = run(&dir, &source, None).unwrap_err();
    assert!(
        matches!(&error, Refused::Image(e) if e.contains("cut short")),
        "{error:?}"
    );
    let source = given(&dir, &whole);
    fs::create_dir(dir.0.join("images/taken")).unwrap();
    assert!(run(&dir, &source, Some("taken")).is_err());
    assert_eq!(fs::read_dir(dir.0.join("images")).unwrap().count(), 1);
}

#[test]
fn packed_images_are_unpacked_and_leave_nothing_else() {
    let dir = dir("system-packed");
    base(&dir);
    let system = gsi(&|_| {});
    let path = dir.0.join("system.bin");
    let gz = |data: &[u8]| {
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        out.write_all(data).unwrap();
        out.finish().unwrap()
    };
    let zip = |name: &str| {
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        out.start_file(name, options).unwrap();
        out.write_all(&system).unwrap();
        out.finish().unwrap().into_inner()
    };
    for data in [gz(&system), zip("system.img")] {
        fs::write(&path, data).unwrap();
        let made = run(&dir, &path, None).unwrap();
        assert_eq!(
            contents(&made.dir.join("img/super.img"))["system_a"],
            system
        );
        assert!(!made.dir.join("system.unpacked").exists());
    }
    let endless = gz(&vec![0; 1 << 20]).repeat(40);
    let cut = gz(&system)[..1000].to_vec();
    let xz = b"\xFD7zXZ\0\0\0".to_vec();
    for (data, why) in [
        (zip("super.img"), "a whole build"),
        (zip("other.img"), "no system.img"),
        (endless, "room for"),
        (cut, "cannot be unpacked"),
        (xz, "unpack it first"),
        (vec![0; 9000], "neither an ext4 nor an erofs"),
        (
            super_disk(&[("system_a", &[&[1; 4096]])]),
            "a super.img with all partitions",
        ),
        (vec![1; 3], "too short"),
    ] {
        fs::write(&path, data).unwrap();
        let error = run(&dir, &path, None).unwrap_err();
        assert!(
            matches!(&error, Refused::Image(e) if e.contains(why)),
            "{error:?}"
        );
    }
    assert_eq!(fs::read_dir(dir.0.join("images")).unwrap().count(), 2);
}

#[test]
fn a_disk_without_room_is_its_own_reason() {
    let dir = dir("system-room");
    let base = base(&dir);
    let source = given(&dir, &gsi(&|_| {}));
    let images = dir.0.join("images");
    let base = Base {
        id: "ours",
        version: "1",
        dir: &base,
        features: &[],
    };
    let target = Target {
        images_dir: &images,
        id: None,
        room: &|bytes| Err(format!("{} KB", bytes >> 10)),
    };
    let result = import(&source, &base, &target, &mut |_, _| {});
    assert!(matches!(result, Err(Refused::Room(_))));
    assert_eq!(fs::read_dir(images).unwrap().count(), 0);
}
