// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What of this computer's files a transfer takes.

use std::fs;
use std::path::PathBuf;

use luz_control::protocol::{ErrorKind, ErrorObject};

use super::{device_name, open, open_apk};

fn folder() -> PathBuf {
    let path = std::env::temp_dir().join(format!("luzvm-files-{}", std::process::id()));
    fs::create_dir_all(&path).expect("the test folder");
    path
}

fn refusal<T>(result: Result<T, ErrorObject>) -> (ErrorKind, String) {
    let error = result.err().expect("a refusal");
    (error.data.kind, error.data.detail.unwrap_or_default())
}

#[test]
fn only_apks_of_this_computer_are_installed() {
    let folder = folder();
    let file = |name: &str, bytes: &[u8]| {
        let path = folder.join(name);
        fs::write(&path, bytes).expect("a test file");
        path.to_string_lossy().into_owned()
    };
    let apk = open_apk(&file("a.APK", b"PK\x03\x04rest")).expect("an APK");
    assert_eq!((apk.name.as_str(), apk.size), ("a.APK", 8));
    let not_apk = (ErrorKind::InvalidParams, "not_apk".to_string());
    assert_eq!(refusal(open_apk(&file("b.apk", b"MZ"))), not_apk);
    assert_eq!(refusal(open_apk(&file("c.apk", b""))), not_apk);
    assert_eq!(refusal(open_apk(&file("d.zip", b"PK"))), not_apk);
    let archive = (ErrorKind::NotSupported, "archive".to_string());
    assert_eq!(refusal(open_apk(&file("e.xapk", b"PK"))), archive);
    let missing = folder.join("none.apk").to_string_lossy().into_owned();
    assert_eq!(refusal(open(&missing)).0, ErrorKind::NotFound);
    let directory = folder.to_string_lossy().into_owned();
    assert_eq!(refusal(open(&directory)).0, ErrorKind::InvalidParams);
    for path in ["a.apk", r"\\.\pipe\luzarix-vm-x", r"..\a.apk"] {
        assert_eq!(refusal(open(path)).0, ErrorKind::InvalidParams, "{path}");
    }
    let _ = fs::remove_dir_all(folder);
}

#[test]
fn a_long_name_is_cut_before_its_extension() {
    assert_eq!(device_name("photo.jpg"), "photo.jpg");
    let cut = device_name(&format!("{}.jpg", "я".repeat(200)));
    assert!(cut.len() <= 240 && cut.ends_with("я.jpg"), "{cut}");
    assert_eq!(device_name(&"a".repeat(300)).len(), 240);
}
