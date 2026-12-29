// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The assembly of a small image against kept results: the same OS disk, initrd and kernel command line, byte for byte.
//! `fixtures/assemble/expected.json` came from the first runtime, a separate program in Python (ADR 0027): disks it made
//! still start. It changes only when the assembly changes on purpose.

use std::fs;
use std::path::{Path, PathBuf};

use luz_device::assemble;
use luz_device::spec::DeviceSpec;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const EXPECTED: &str = include_str!("fixtures/assemble/expected.json");
const PARTS: [&str; 7] = [
    "boot",
    "init_boot",
    "vendor_boot",
    "vbmeta",
    "vbmeta_system",
    "vbmeta_vendor_dlkm",
    "vbmeta_system_dlkm",
];
const BLOCK: u32 = 4096;

fn chunk(kind: u16, total: u32) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend(kind.to_le_bytes());
    data.extend(0u16.to_le_bytes());
    data.extend(1u32.to_le_bytes());
    data.extend(total.to_le_bytes());
    data
}

/// A 4-block Android sparse image: raw, fill, don't care, zero fill.
fn sparse_image() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend(0xED26_FF3Au32.to_le_bytes());
    for value in [1u16, 0, 28, 12] {
        data.extend(value.to_le_bytes());
    }
    for value in [BLOCK, 4, 4, 0] {
        data.extend(value.to_le_bytes());
    }
    data.extend(chunk(0xCAC1, 12 + BLOCK));
    data.extend((0..BLOCK).map(|index| (index % 256) as u8));
    data.extend(chunk(0xCAC2, 16));
    data.extend([0xab, 0xcd, 0xef, 0x01]);
    data.extend(chunk(0xCAC3, 12));
    data.extend(chunk(0xCAC2, 16));
    data.extend([0; 4]);
    data
}

fn write_image(image: &Path) {
    fs::create_dir_all(image.join("img")).expect("the test folder");
    fs::write(image.join("vendor_ramdisk"), b"VENDOR-RAMDISK".repeat(10)).expect("the test folder");
    fs::write(image.join("generic_ramdisk"), b"GENERIC-RAMDISK".repeat(7))
        .expect("the test folder");
    let bootconfig = "androidboot.hardware=cutf_cvm\nandroidboot.slot_suffix=_b\n# note\n";
    fs::write(image.join("bootconfig.txt"), bootconfig).expect("the test folder");
    fs::write(image.join("cmdline.txt"), "bootconfig loglevel=4 \n").expect("the test folder");
    let wallpapers =
        json!({"variants": ["aurora", "dunes"], "sizes": [[1080, 1920], [1080, 2400]]});
    fs::write(image.join("wallpapers.json"), wallpapers.to_string()).expect("the test folder");
    for (index, name) in PARTS.iter().enumerate() {
        let data = vec![index as u8 + 1; 1000 + index * 777];
        fs::write(image.join("img").join(format!("{name}.img")), data).expect("the test folder");
    }
    fs::write(image.join("img").join("super.img"), sparse_image()).expect("the test folder");
}

fn hash(path: &Path) -> String {
    let digest = Sha256::digest(fs::read(path).expect("the test folder"));
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parity_device(root: &Path, fields: &Value) -> DeviceSpec {
    let mut fields = fields.clone();
    fields["device_dir"] = json!(root.join("device"));
    fields["image_dir"] = json!(root.join("image"));
    serde_json::from_value(fields).expect("spec")
}

fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("luz-assemble-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("device")).expect("the test folder");
    write_image(&root.join("image"));
    root
}

#[test]
fn builds_the_same_bytes_as_ever() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let root = folder("parity");
    let spec = parity_device(&root, &expected["spec"]);
    let disk = assemble::os_disk(&spec).expect("OS disk");
    assert_eq!(
        fs::metadata(&disk).unwrap().len(),
        expected["os_disk_bytes"].as_u64().unwrap()
    );
    assert_eq!(hash(&disk), expected["os_disk"].as_str().unwrap());
    let initrd = assemble::initrd(&spec).expect("initrd");
    assert_eq!(hash(&initrd), expected["initrd"].as_str().unwrap());
    let cmdline = assemble::kernel_cmdline(&spec).expect("command line");
    assert_eq!(cmdline, expected["cmdline"].as_str().unwrap());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_os_disk_is_built_once_and_a_failed_build_leaves_nothing() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let root = folder("once");
    let spec = parity_device(&root, &expected["spec"]);
    let part = root.join("image").join("img").join("boot.img");
    fs::rename(&part, root.join("boot.img")).unwrap();
    assert!(
        assemble::os_disk(&spec).is_err(),
        "an image without its boot partition"
    );
    assert_eq!(fs::read_dir(&spec.device_dir).unwrap().count(), 0);
    fs::rename(root.join("boot.img"), &part).unwrap();
    let disk = assemble::os_disk(&spec).unwrap();
    fs::write(&disk, b"the user's data").unwrap();
    assemble::os_disk(&spec).unwrap();
    assert_eq!(fs::read(&disk).unwrap(), b"the user's data");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_kernel_does_not_report_every_system_call_of_a_denial() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let root = folder("cmdline");
    let spec = parity_device(&root, &expected["spec"]);
    let words = "printk.devkmsg=on audit=1 panic=-1 bootconfig\n";
    fs::write(root.join("image").join("cmdline.txt"), words).unwrap();
    assert_eq!(
        assemble::kernel_cmdline(&spec).unwrap(),
        "printk.devkmsg=on panic=-1 bootconfig virtio_snd.msg_timeout_ms=60000 console=ttyS0 earlycon=uart8250,io,0x3f8"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_clone_resets_its_identity_until_the_marker_is_gone() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let root = folder("clone");
    let spec = parity_device(&root, &expected["spec"]);
    let key = "androidboot.luzarix.identity_reset";
    assert!(!assemble::boot_properties(&spec).unwrap().contains_key(key));
    fs::write(spec.file(assemble::IDENTITY_RESET), "clone of a\n").unwrap();
    assert_eq!(assemble::boot_properties(&spec).unwrap()[key], "1");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_picked_apps_are_told_to_the_image() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let root = folder("apps");
    let mut fields = expected["spec"].clone();
    let key = "androidboot.luzarix.apps";
    let none = assemble::boot_properties(&parity_device(&root, &fields)).unwrap();
    assert!(!none.contains_key(key));
    fields["apps"] = json!(["clock", "notes"]);
    let two = assemble::boot_properties(&parity_device(&root, &fields)).unwrap();
    assert_eq!(two[key], "clock,notes");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn root_switched_off_holds_against_the_user_s_own_properties() {
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    let root = folder("root");
    let mut fields = expected["spec"].clone();
    let key = "androidboot.luzarix.root";
    let open = assemble::boot_properties(&parity_device(&root, &fields)).unwrap();
    assert!(!open.contains_key(key), "as before the switch");
    fields["root"] = json!(false);
    fields["extra_boot"] = json!({ key: "on" });
    let closed = assemble::boot_properties(&parity_device(&root, &fields)).unwrap();
    assert_eq!(closed[key], "off");
    fs::remove_dir_all(root).unwrap();
}
