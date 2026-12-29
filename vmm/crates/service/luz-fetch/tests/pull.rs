// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Pulls from a loopback release (no internet): signatures, parts, zstd, resume, refusals, cancellation.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use luz_fetch::error::FetchErrorKind;
use luz_fetch::install::Stage;
use luz_fetch::loopback::release::{Pack, Packing, content, publish};
use luz_fetch::loopback::{Server, TestKey};
use luz_fetch::{Fetcher, find, staging_folder};

fn folder(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("luz-fetch-{tag}-{}", std::process::id()));
    fs::remove_dir_all(&root).ok();
    fs::create_dir_all(&root).expect("folder");
    root
}

fn image(kernel: Vec<u8>, disk: Vec<u8>) -> Pack {
    Pack {
        kind: "image",
        id: "android-17-x86_64-luz",
        version: "2026.12.6",
        files: vec![
            ("kernel", kernel, Packing::Plain),
            ("vendor_ramdisk", content(5000, 3), Packing::Zstd),
            ("img/super.img", disk, Packing::Parts(700)),
        ],
    }
}

fn pull(
    fetcher: &Fetcher,
    target: &std::path::Path,
    cancel: &AtomicBool,
) -> luz_fetch::error::Result<Vec<Stage>> {
    let catalog = fetcher.catalog()?;
    let item = find(&catalog, "image", Some("android-17-x86_64-luz"), None, None)?;
    let mut stages = Vec::new();
    fetcher.pull(&catalog, item, target, cancel, &mut |stage, done, total| {
        assert!(done <= total, "{stage:?} {done} of {total}");
        if stages.last() != Some(&stage) {
            stages.push(stage);
        }
    })?;
    Ok(stages)
}

#[test]
fn pulls_a_signed_image_with_parts_and_zstd() {
    let server = Server::start();
    let key = TestKey::new(7);
    let disk = content(20_000, 9);
    let source = publish(
        &server,
        &key,
        &[image(content(3000, 1), disk.clone())],
        &|_| {},
    );
    let fetcher = Fetcher::new(&source, &[key.public_line()]).expect("fetcher");
    let catalog = fetcher.catalog().expect("catalog");
    assert_eq!(catalog.doc.release, "0.1.0");
    assert!(catalog.base.ends_with("/releases/download/v0.1.0/"));
    let root = folder("pull");
    let target = root.join("android-17-x86_64-luz");
    let stages = pull(&fetcher, &target, &AtomicBool::new(false)).expect("pull");
    assert_eq!(
        stages,
        [
            Stage::Manifest,
            Stage::Download,
            Stage::Unpack,
            Stage::Install
        ]
    );
    assert_eq!(fs::read(target.join("img/super.img")).expect("super"), disk);
    assert_eq!(
        fs::read(target.join("vendor_ramdisk")).expect("ramdisk"),
        content(5000, 3)
    );
    assert!(target.join("pack.json").is_file() && target.join("pack.json.minisig").is_file());
    assert!(!target.join(".pieces").exists());
    let item = catalog.doc.items[0].clone();
    assert!(!staging_folder(&target, &item).exists());
    let parts = server
        .seen()
        .iter()
        .filter(|(path, _)| path.contains(".zst.0"))
        .count();
    assert!(parts >= 2, "the parts were downloaded one by one");
    fs::remove_dir_all(root).ok();
}

#[test]
fn a_cut_download_resumes_with_range() {
    let server = Server::start();
    let key = TestKey::new(7);
    let source = publish(
        &server,
        &key,
        &[image(content(9000, 1), content(4000, 2))],
        &|_| {},
    );
    let kernel = "/releases/download/v0.1.0/android-17-x86_64-luz-2026.12.6.kernel";
    server.cut(kernel, 4000);
    let fetcher = Fetcher::new(&source, &[key.public_line()]).expect("fetcher");
    let root = folder("resume");
    let target = root.join("android-17-x86_64-luz");
    let error = pull(&fetcher, &target, &AtomicBool::new(false)).expect_err("cut");
    assert_eq!(error.kind, FetchErrorKind::Network, "{error}");
    pull(&fetcher, &target, &AtomicBool::new(false)).expect("resumed");
    assert_eq!(
        fs::read(target.join("kernel")).expect("kernel"),
        content(9000, 1)
    );
    let ranges: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|(path, _)| path == kernel)
        .collect();
    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[1].1.as_deref(), Some("bytes=4000-"));
    fs::remove_dir_all(root).ok();
}

#[test]
fn a_wrong_digest_is_refused_and_deleted() {
    let server = Server::start();
    let key = TestKey::new(7);
    let source = publish(
        &server,
        &key,
        &[image(content(3000, 1), content(4000, 2))],
        &|manifest| {
            manifest["files"][2]["sha256"] = serde_json::json!("0".repeat(64));
        },
    );
    let fetcher = Fetcher::new(&source, &[key.public_line()]).expect("fetcher");
    let root = folder("digest");
    let target = root.join("android-17-x86_64-luz");
    let error = pull(&fetcher, &target, &AtomicBool::new(false)).expect_err("digest");
    assert_eq!(error.kind, FetchErrorKind::Mismatch, "{error}");
    assert!(
        error
            .url
            .as_deref()
            .is_some_and(|url| url.ends_with("super.img.zst"))
    );
    assert!(!target.exists());
    assert!(
        !root
            .join(".pull-android-17-x86_64-luz-2026.12.6/img/super.img")
            .exists()
    );
    fs::remove_dir_all(root).ok();
}

/// A volume that reserves a file's room (NTFS); elsewhere the disk fills while the files are written.
#[cfg(windows)]
#[test]
fn a_pack_larger_than_the_disk_is_refused_before_its_download() {
    let server = Server::start();
    let key = TestKey::new(7);
    let source = publish(
        &server,
        &key,
        &[image(content(3000, 1), content(4000, 2))],
        &|manifest| manifest["files"][2]["size_bytes"] = serde_json::json!(1u64 << 50),
    );
    let fetcher = Fetcher::new(&source, &[key.public_line()]).expect("fetcher");
    let root = folder("room");
    let target = root.join("android-17-x86_64-luz");
    let error = pull(&fetcher, &target, &AtomicBool::new(false)).expect_err("room");
    assert_eq!(error.kind, FetchErrorKind::Io, "{error}");
    assert!(
        error.message.contains("needs 1125899907 MB more"),
        "{error}"
    );
    let files = |(path, _): &(String, _)| path.contains("2026.12.6.") && !path.contains(".pack.");
    assert!(
        !server.seen().iter().any(files),
        "nothing of the pack was downloaded"
    );
    let staging = root.join(".pull-android-17-x86_64-luz-2026.12.6");
    assert!(!staging.exists(), "no empty folder is left");
    fs::create_dir_all(staging.join(".pieces")).expect("pieces");
    fs::write(staging.join(".pieces/0"), [1; 10]).expect("piece");
    pull(&fetcher, &target, &AtomicBool::new(false)).expect_err("room");
    assert!(
        staging.join(".pieces/0").is_file(),
        "what an earlier attempt downloaded stays"
    );
    fs::remove_dir_all(root).ok();
}

#[test]
fn a_source_without_a_release_says_so() {
    let server = Server::start();
    let fetcher = Fetcher::new(&format!("{}/releases", server.url), &[]).expect("fetcher");
    let error = fetcher.catalog().expect_err("no release");
    assert_eq!(error.kind, FetchErrorKind::Network);
    assert!(error.message.contains("nothing is published"), "{error}");
    assert!(
        error
            .url
            .is_some_and(|url| url.ends_with("/latest/download/catalog.json"))
    );
    let nobody = Fetcher::new("http://127.0.0.1:9/releases", &[]).expect("fetcher");
    let error = nobody.catalog().expect_err("no server");
    assert_eq!(error.kind, FetchErrorKind::Network);
    assert!(error.message.contains("cannot be reached"), "{error}");
}

#[test]
fn a_catalog_of_another_key_is_refused() {
    let server = Server::start();
    let source = publish(
        &server,
        &TestKey::new(7),
        &[image(vec![1; 10], vec![2; 10])],
        &|_| {},
    );
    let fetcher = Fetcher::new(&source, &[TestKey::new(8).public_line()]).expect("fetcher");
    let error = fetcher.catalog().expect_err("foreign key");
    assert_eq!(error.kind, FetchErrorKind::Signature, "{error}");
    let fetcher = Fetcher::new(&source, &[]).expect("no keys");
    assert_eq!(
        fetcher.catalog().expect_err("no key").kind,
        FetchErrorKind::Signature
    );
}

#[test]
fn a_cancelled_pull_keeps_its_staging_folder() {
    let server = Server::start();
    let key = TestKey::new(7);
    let source = publish(
        &server,
        &key,
        &[image(content(3000, 1), content(4000, 2))],
        &|_| {},
    );
    let fetcher = Fetcher::new(&source, &[key.public_line()]).expect("fetcher");
    let root = folder("cancel");
    let target = root.join("android-17-x86_64-luz");
    let error = pull(&fetcher, &target, &AtomicBool::new(true)).expect_err("cancelled");
    assert_eq!(error.kind, FetchErrorKind::Cancelled);
    assert!(root.join(".pull-android-17-x86_64-luz-2026.12.6").is_dir());
    assert!(!target.exists());
    pull(&fetcher, &target, &AtomicBool::new(false)).expect("after the cancel");
    fs::remove_dir_all(root).ok();
}

#[test]
fn plain_http_only_to_this_machine() {
    assert!(Fetcher::new("http://example.com/releases", &[]).is_err());
    assert!(Fetcher::new("https://github.com/Luzarix/Luzarix-Emulator/releases", &[]).is_ok());
    assert!(Fetcher::new("http://127.0.0.1:9/releases", &[]).is_ok());
    assert!(Fetcher::new("http://127.0.0.1.example.com/releases", &[]).is_err());
}
