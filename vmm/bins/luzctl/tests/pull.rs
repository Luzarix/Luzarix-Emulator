// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Downloads from the command line over a loopback release (ADR 0028): the catalog, a runtime pack, an image with its
//! progress, a pull that ends with the command (Ctrl-C), the exit codes.
#![cfg(windows)]

mod common;

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{Setup, json, luzctl, service_with};
use luz_fetch::loopback::release::{Pack, Packing, asset_path, content, publish};
use luz_fetch::loopback::{Server, TestKey};
use luz_library::downloads::Downloads;
use luz_library::runtimes::RuntimeSource;

const IMAGE: &str = "android-17-x86_64-pulled";

/// A service without a runtime pack whose downloads come from a release on `server`.
fn clean_machine(tag: &str, server: &Server) -> Setup {
    let packs = [
        Pack {
            kind: "runtime",
            id: "runtime-windows-x86_64",
            version: "0.1.0",
            files: vec![("crosvm.exe", content(4000, 5), Packing::Zstd)],
        },
        Pack {
            kind: "image",
            id: IMAGE,
            version: "2026.12.9",
            files: vec![("kernel", content(60_000, 1), Packing::Plain)],
        },
    ];
    let key = TestKey::new(7);
    let source = publish(server, &key, &packs, &|_| {});
    let trusted = serde_json::json!({
        "download": { "source": source, "trusted_keys": [key.public_line()] } });
    service_with(tag, |dirs, settings| {
        settings.pack = RuntimeSource::Installed(Downloads::runtime_packs_dir(&dirs.data));
        fs::create_dir_all(&dirs.config).expect("config folder");
        fs::write(dirs.config.join("settings.json"), trusted.to_string()).expect("settings");
    })
}

#[test]
fn a_first_run() {
    let server = Server::start();
    let setup = clean_machine("first-run", &server);
    let (code, text) = luzctl(&setup, "catalog");
    assert_eq!(code, 0, "{text}");
    assert!(
        text.starts_with("release 0.1.0 (dev) from http://127.0.0.1:"),
        "{text}"
    );
    let (code, text) = luzctl(&setup, "runtime list");
    assert_eq!(code, 0);
    assert!(text.contains("no runtime pack is installed"), "{text}");
    let (code, text) = luzctl(&setup, "runtime pull");
    assert_eq!(code, 0, "{text}");
    for part in [
        "download 100 %",
        "unpack   100 %",
        "install  100 %",
        "in_use",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(json(&setup, "runtime list")["in_use"]["version"], "0.1.0");
    let (code, text) = luzctl(&setup, &format!("images pull {IMAGE} --version 2026.12.9"));
    assert_eq!(code, 0, "{text}");
    assert_eq!(json(&setup, &format!("images pull {IMAGE}"))["id"], IMAGE);
    let items = json(&setup, "catalog --refresh")["items"].clone();
    assert!(
        items
            .as_array()
            .expect("items")
            .iter()
            .all(|item| item["installed"] == true)
    );
}

#[test]
fn the_pull_ends_with_the_command() {
    let server = Server::start();
    let setup = clean_machine("ctrl-c", &server);
    let kernel = asset_path(&format!("{IMAGE}-2026.12.9.kernel"));
    server.slow(&kernel, Duration::from_millis(50));
    let mut pull = Command::new(env!("CARGO_BIN_EXE_luzctl"))
        .args(["images", "pull", IMAGE])
        .env("LUZD_ENDPOINT", &setup.endpoint)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("luzctl runs");
    let mut progress = BufReader::new(pull.stderr.take().expect("stderr")).lines();
    let started = progress.any(|line| line.is_ok_and(|line| line.starts_with("download")));
    assert!(started, "the download began");
    // What Ctrl-C does to it: the process ends, and its connection with it.
    pull.kill().expect("the command ends");
    pull.wait().expect("the command ends");
    let item = format!("pull cancel {IMAGE}@2026.12.9");
    let deadline = Instant::now() + Duration::from_secs(5);
    while luzctl(&setup, &item).0 != 4 {
        assert!(Instant::now() < deadline, "the service still pulls");
    }
    let (_, text) = luzctl(&setup, "images list");
    assert!(!text.contains(IMAGE), "{text}");
}

#[test]
fn exit_codes_of_downloads() {
    let server = Server::start();
    let setup = clean_machine("codes", &server);
    server.put(
        &asset_path("runtime-windows-x86_64-0.1.0.crosvm.exe.zst"),
        vec![0; 10],
    );
    let cases = [
        ("images pull android-99", 4, "no android-99"),
        ("runtime pull --version 9.9", 4, "no runtime 9.9"),
        ("runtime pull", 10, "crosvm.exe.zst"),
        ("pull cancel nothing@1", 4, "no pull"),
        ("images pull", 2, "usage"),
        ("network operators --country QQ", 4, "no operator"),
    ];
    for (args, expected, says) in cases {
        let (code, text) = luzctl(&setup, args);
        assert_eq!(code, expected, "{args}: {text}");
        assert!(text.contains(says), "{args}: {text}");
    }
    let (code, text) = luzctl(&setup, "network operators --country de");
    assert_eq!(code, 0);
    assert!(text.contains("Germany") && text.contains("26201"), "{text}");
    assert!(
        luzctl(&setup, "service status")
            .1
            .contains("hypervisor  ready")
    );
}
