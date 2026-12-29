// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the manifest reader, with manifests made by hand; other tests make their APK files with [`write_apk`].

use std::fs;
use std::io::Write;

use super::*;

fn chunk(kind: u16, header: u16, body: &[u8]) -> Vec<u8> {
    let mut out = kind.to_le_bytes().to_vec();
    out.extend_from_slice(&header.to_le_bytes());
    out.extend_from_slice(&((8 + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn pool(strings: &[&str]) -> Vec<u8> {
    let mut offsets = Vec::new();
    let mut data = Vec::new();
    for s in strings {
        offsets.extend_from_slice(&(data.len() as u32).to_le_bytes());
        data.push(s.len() as u8);
        data.push(s.len() as u8);
        data.extend_from_slice(s.as_bytes());
        data.push(0);
    }
    let mut body = (strings.len() as u32).to_le_bytes().to_vec();
    body.extend_from_slice(&0u32.to_le_bytes());
    body.extend_from_slice(&UTF8_FLAG.to_le_bytes());
    body.extend_from_slice(&((28 + offsets.len()) as u32).to_le_bytes());
    body.extend_from_slice(&0u32.to_le_bytes());
    body.extend_from_slice(&offsets);
    body.extend_from_slice(&data);
    chunk(STRING_POOL, 28, &body)
}

fn element(name: u32, attrs: &[(u32, u32)]) -> Vec<u8> {
    let mut body = vec![0u8; 8]; // line number, comment
    for v in [NO_INDEX, name] {
        body.extend_from_slice(&v.to_le_bytes());
    }
    for v in [20u16, 20, attrs.len() as u16, 0, 0, 0] {
        body.extend_from_slice(&v.to_le_bytes());
    }
    for (attr, value) in attrs {
        for v in [NO_INDEX, *attr, *value, 0x0300_0008, *value] {
            body.extend_from_slice(&v.to_le_bytes());
        }
    }
    chunk(START_ELEMENT, 16, &body)
}

/// The manifest of `package` for `min_sdk` that asks for `permissions`.
pub(crate) fn manifest_of(package: &str, min_sdk: u32, permissions: &[&str]) -> Vec<u8> {
    let mut strings = vec!["name", "minSdkVersion", "package"];
    strings.extend(["manifest", "uses-sdk", "uses-permission", package]);
    strings.extend(permissions);
    let mut body = pool(&strings);
    let ids = [NAME.to_le_bytes(), MIN_SDK.to_le_bytes()].concat();
    body.extend(chunk(RESOURCE_MAP, 8, &ids));
    body.extend(element(3, &[(2, 6)]));
    let mut sdk = element(4, &[(1, 0)]);
    let value = sdk.len() - 12; // raw value, then size, type and the number
    sdk[value..value + 4].copy_from_slice(&NO_INDEX.to_le_bytes());
    sdk[value + 4..value + 8].copy_from_slice(&0x1000_0008u32.to_le_bytes());
    sdk[value + 8..].copy_from_slice(&min_sdk.to_le_bytes());
    body.extend(sdk);
    for index in 0..permissions.len() {
        body.extend(element(5, &[(0, 7 + index as u32)]));
    }
    chunk(0x0003, 8, &body)
}

/// An APK with native libraries (`lib/x86_64/a.so`, compressed), with the look of a signature when `signed`.
pub(crate) fn write_apk(path: &Path, manifest: &[u8], libraries: &[&str], signed: bool) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("AndroidManifest.xml", options).unwrap();
    zip.write_all(manifest).unwrap();
    for name in libraries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(b"\x7fELF library").unwrap();
    }
    zip.finish().unwrap();
    if signed {
        let mut data = fs::read(path).unwrap();
        let end = data.len() - 22;
        let directory = u32_at(&data, end + 16).unwrap();
        let mut block = Vec::new();
        block.extend(36u64.to_le_bytes()); // the length after this number
        block.extend(4u64.to_le_bytes());
        block.extend(0x7109_871au32.to_le_bytes());
        block.extend(36u64.to_le_bytes());
        block.extend(b"APK Sig Block 42");
        let moved = directory + block.len() as u32;
        data[end + 16..end + 20].copy_from_slice(&moved.to_le_bytes());
        let at = directory as usize;
        data.splice(at..at, block);
        fs::write(path, data).unwrap();
    }
}

#[test]
fn versions_of_android_are_read() {
    let manifest = parse(&manifest_of("org.example.a", 26, &["android.permission.A"])).unwrap();
    assert_eq!(manifest.package, "org.example.a");
    assert_eq!((manifest.min_sdk, manifest.target_sdk), (26, 26));
    assert_eq!(manifest.permissions, ["android.permission.A"]);
    assert_eq!(manifest.split, None);
}

/// A small file whose strings share their bytes must not become gigabytes.
#[test]
fn shared_strings_are_bounded() {
    let count = 200_000u32;
    let mut body = count.to_le_bytes().to_vec();
    for value in [0, UTF8_FLAG, 28 + count * 4, 0] {
        body.extend(value.to_le_bytes());
    }
    body.extend(vec![0u8; count as usize * 4]);
    body.extend([0x80, 1, 0xff, 0xff]); // a string of 32767 bytes
    body.extend(vec![b'a'; 0x7fff]);
    assert!(parse(&chunk(0x0003, 8, &chunk(STRING_POOL, 28, &body))).is_none());
}

#[test]
fn package_and_permissions_are_read() {
    let strings = [
        "name",
        "package",
        "manifest",
        "uses-permission",
        "com.example",
        "android.permission.A",
    ];
    let mut body = pool(&strings);
    body.extend(chunk(RESOURCE_MAP, 8, &NAME.to_le_bytes()));
    body.extend(element(2, &[(1, 4)]));
    body.extend(element(3, &[(0, 5)]));
    let manifest = parse(&chunk(0x0003, 8, &body)).unwrap();
    assert_eq!(manifest.package, "com.example");
    assert_eq!(
        manifest.permissions,
        vec!["android.permission.A".to_string()]
    );
}

#[test]
fn garbage_is_refused() {
    assert!(parse(&[3, 0, 8, 0, 255, 255, 0, 0, 1, 2]).is_none());
    assert!(parse(b"").is_none());
}
