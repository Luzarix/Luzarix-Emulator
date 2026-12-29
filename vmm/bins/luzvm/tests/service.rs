// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The program under the service's `Luzvm` runtime: launch, follow, the reason of a failed start, clone.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::types::devices::StopCause;
use luz_library::images::Image;
use luz_library::runtimes::RuntimeSource;
use luz_library::settings::Settings;
use luz_runner::luzvm::Luzvm;
use luz_runner::runtime::{Launch, Runtime};
use serde_json::{Value, json};

const LUZVM: &str = env!("CARGO_BIN_EXE_luzvm");

/// A runtime whose crosvm is `luzvm` itself: it refuses crosvm's arguments and ends at once.
fn runtime(root: &Path) -> Luzvm {
    fs::create_dir_all(root.join("images")).expect("the test folder");
    let settings = Settings {
        images_dir: root.join("images"),
        runtime_dir: root.join("runtime"),
        pack: RuntimeSource::Settings(PathBuf::from(LUZVM)),
    };
    Luzvm::new(PathBuf::from(LUZVM), settings, root.join("cache"))
}

fn image(root: &Path) -> Image {
    let path = root.join("images").join("one");
    fs::create_dir_all(&path).expect("the test folder");
    for name in [
        "vendor_ramdisk",
        "generic_ramdisk",
        "bootconfig.txt",
        "cmdline.txt",
    ] {
        fs::write(path.join(name), "").expect("the test folder");
    }
    let info = json!({"id": "one", "version": "1", "android": "17", "api_level": 37, "arch": "x86_64",
        "variant": "luz", "description": "", "source": "catalog", "size_bytes": 0, "devices": 0, "installed_at_ms": 0});
    Image {
        info: serde_json::from_value(info).expect("image"),
        path,
        calm_wallpapers: Vec::new(),
    }
}

/// A device of the user can hold the usual one while the tests run.
fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    listener.local_addr().expect("its address").port()
}

fn wait_for_the_end(runtime: &Luzvm, pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while runtime.alive(pid) {
        assert!(Instant::now() < deadline, "luzvm {pid} still runs");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_service_starts_follows_and_clones_a_device() {
    let root = std::env::temp_dir().join(format!("luzvm-service-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (runtime, image) = (runtime(&root), image(&root));
    assert_eq!(runtime.problems(), []);
    let record = serde_json::from_value(
        json!({"id": format!("service-{}", std::process::id()), "name": "One",
        "creator": "test", "created_at_ms": 0, "adb_port": free_port(),
        "config": {"luz_config": "1.3", "profile": "testing", "image": {"id": "one"}}}),
    )
    .expect("record");
    let launch = |device_dir: PathBuf| Launch {
        record: &record,
        image: &image,
        device_dir,
        layers: Vec::new(),
        cold: false,
        proxy: None,
        exit: None,
    };

    // The image has no partitions: the start fails before crosvm, and the service reads why.
    let failed = root.join("failed");
    let pid = runtime.launch(&launch(failed.clone())).expect("launch");
    wait_for_the_end(&runtime, pid);
    let reason = runtime.last_error(&failed).expect("a reason");
    assert!(reason.starts_with("OS disk:"), "{reason}");

    // With a disk crosvm starts, and its end is the runtime's.
    let device = root.join("device");
    fs::create_dir_all(&device).unwrap();
    fs::write(device.join("os_disk.img"), vec![7u8; 1 << 20]).unwrap();
    let pid = runtime.launch(&launch(device.clone())).expect("launch");
    wait_for_the_end(&runtime, pid);
    let log = fs::read_to_string(device.join("runtime.jsonl")).unwrap();
    assert!(log.contains("crosvm exited with 2"), "{log}");
    // crosvm failed, before Android had booted (ADR 0046).
    let cause = runtime.end_cause(&device);
    assert_eq!(cause, Some((StopCause::VmFailed, false)));
    let spec: Value =
        serde_json::from_str(&fs::read_to_string(device.join("device.json")).unwrap()).unwrap();
    assert_eq!(spec["cache_dir"], json!(root.join("cache")));

    let copy = root.join("copy");
    runtime.clone_disks(&device, &copy).expect("clone");
    assert_eq!(
        fs::metadata(copy.join("os_disk.img")).unwrap().len(),
        1 << 20
    );
    let again = runtime.clone_disks(&device, &copy).unwrap_err();
    assert!(again.contains("is not empty"), "{again}");
    fs::remove_dir_all(&root).unwrap();
}

/// The address of a proxy of the list goes through the environment (ADR 0049): both sides name the variable and the mark in
/// `device.json` alike, and without the address the device does not start.
#[test]
fn a_proxy_of_the_list_reaches_the_runtime_and_no_file() {
    let root = std::env::temp_dir().join(format!("luzvm-proxy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (runtime, image) = (runtime(&root), image(&root));
    let record = serde_json::from_value(
        json!({"id": format!("proxy-{}", std::process::id()), "name": "One",
        "creator": "test", "created_at_ms": 0, "adb_port": free_port(),
        "config": {"luz_config": "1.4", "profile": "testing", "image": {"id": "one"}, "network":
            {"mode": "wifi", "proxy_id": "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35"}}}),
    )
    .expect("record");
    let device = root.join("device");
    fs::create_dir_all(&device).unwrap();
    fs::write(device.join("os_disk.img"), vec![7u8; 1 << 20]).unwrap();
    let launch = |proxy: Option<&str>| Launch {
        record: &record,
        image: &image,
        device_dir: device.clone(),
        layers: Vec::new(),
        cold: false,
        proxy: proxy.map(str::to_string),
        exit: None,
    };
    assert!(runtime.launch(&launch(None)).unwrap_err().contains("proxy"));
    assert!(!device.join("device.json").exists());

    // This pack has no luz-net: a runtime that got the address says so, one without it would miss the address.
    let pid = runtime
        .launch(&launch(Some("socks5://u:hunter2@192.0.2.1:1080")))
        .expect("launch");
    wait_for_the_end(&runtime, pid);
    let reason = runtime.last_error(&device).expect("a reason");
    assert!(reason.contains("needs luz-net"), "{reason}");
    for entry in fs::read_dir(&device).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read(&path).unwrap_or_default();
        let found = text.windows(7).any(|part| part == b"hunter2");
        assert!(!found, "{}", path.display());
    }
    fs::remove_dir_all(&root).unwrap();
}
