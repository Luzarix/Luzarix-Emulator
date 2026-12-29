// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The program's subcommands, exit codes and error output, as the service and scripts use them.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{Value, json};

fn luzvm(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_luzvm"))
        .args(args)
        .output()
        .expect("luzvm")
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("luzvm-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the test folder");
    dir
}

#[test]
fn names_its_version_and_its_usage() {
    let version = luzvm(&["--version"]);
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        concat!("luzvm ", env!("CARGO_PKG_VERSION"))
    );
    for args in [&[][..], &["run"], &["clone", "a"], &["restart", "x"]] {
        let wrong = luzvm(args);
        assert_eq!(wrong.status.code(), Some(2), "{args:?}");
        assert!(errors(&wrong).contains("usage: luzvm run"), "{args:?}");
    }
}

#[test]
fn a_start_that_fails_says_why_on_stderr() {
    let dir = folder("start");
    let spec = dir.join("device.json");
    let missing = luzvm(&["run", spec.to_str().unwrap()]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(errors(&missing).contains("cannot read"));
    let device = json!({"uuid": "cli", "name": "x", "device_dir": dir.join("device"),
        "image_dir": dir.join("none"), "crosvm": dir.join("crosvm.exe")});
    fs::write(&spec, device.to_string()).unwrap();
    let no_image = luzvm(&["run", spec.to_str().unwrap()]);
    assert_eq!(no_image.status.code(), Some(2));
    assert!(
        errors(&no_image).contains("OS disk"),
        "{}",
        errors(&no_image)
    );
    assert!(
        fs::read_to_string(dir.join("device").join("runtime.jsonl"))
            .unwrap()
            .contains("OS disk")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clones_a_device_folder() {
    let dir = folder("clone");
    let (source, target) = (dir.join("a"), dir.join("b"));
    fs::create_dir_all(&source).unwrap();
    let args = ["clone", source.to_str().unwrap(), target.to_str().unwrap()];
    let empty = luzvm(&args);
    assert_eq!(empty.status.code(), Some(1));
    assert!(errors(&empty).contains("start the device once first"));
    fs::write(source.join("os_disk.img"), vec![1u8; 2 << 20]).unwrap();
    let copied = luzvm(&args);
    assert!(copied.status.success(), "{}", errors(&copied));
    let report: Value = serde_json::from_slice(&copied.stdout).unwrap();
    assert_eq!(report["written_bytes"], 2 << 20);
    assert!(target.join("identity-reset").is_file());
    fs::remove_dir_all(dir).unwrap();
}
