// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use std::io::Read;

use super::*;
use crate::bundle::Made;

const ID: &str = "5ab8b261-1124-4a8d-9dfc-85a3e095feb4";

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Place {
    fn new(name: &str) -> Place {
        let root = std::env::temp_dir().join(format!("luz-diag-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("device/tombstones")).unwrap();
        Place(root)
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        fs::write(self.0.join("device").join(name), content).unwrap();
    }

    fn bundle(&self, running: bool, memory: bool) -> (Made, zip::ZipArchive<fs::File>) {
        let path = self.0.join("device");
        let folder = DeviceFolder {
            path: &path,
            running,
            memory,
        };
        let mut mask = Mask::new(None);
        folder.teach(&mut mask);
        let mut bundle = Bundle::begin(&self.0.join("out"), "Phone", SystemTime::now()).unwrap();
        folder.collect(&mut bundle, &mask).unwrap();
        add_service_log(&mut bundle, &mask, &self.0.join("luzd.log"), ID).unwrap();
        let made = bundle.finish().unwrap();
        let archive = zip::ZipArchive::new(fs::File::open(&made.path).unwrap()).unwrap();
        (made, archive)
    }
}

fn text(archive: &mut zip::ZipArchive<fs::File>, name: &str) -> String {
    let mut text = String::new();
    let mut file = archive.by_name(name).unwrap();
    file.read_to_string(&mut text).unwrap();
    text
}

/// Whose virtual machine monitor crashed, with files that are nobody's business.
fn crashed() -> Place {
    let place = Place::new("crashed");
    place.write(
        "runtime.jsonl",
        "{\"msg\":\"network: upstream socks5://bob@203.0.113.9:1080\"}\n",
    );
    place.write("luz-net.log", "tcp 203.0.113.9: refused\n");
    place.write("exit.json", r#"{"reason":"vm_ended","booted":true}"#);
    place.write(
        "crosvm-crash.log",
        "crosvm run-main (pid 1) crashed: 0xc0000005\n",
    );
    place.write("crosvm-crash-1.dmp", "MDMP1");
    place.write("modem.log", "20:53:54 > AT+CICCID\n");
    place.write("os_disk.img", "disk");
    place.write("device.json", r#"{"adb_public_key":"QAAA maria@PC"}"#);
    for number in 0..12 {
        place.write(&format!("tombstones/tombstone-{number}.txt"), "*** ***\n");
    }
    fs::write(
        place.0.join("luzd.log"),
        format!("1 device {ID} ended\n2 another one\n"),
    )
    .unwrap();
    place
}

#[test]
fn a_crashed_device() {
    let place = crashed();
    let (made, mut archive) = place.bundle(false, false);
    let names: Vec<&str> = made.files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(
        names[..4],
        [
            "logs/runtime.jsonl",
            "logs/luz-net.log",
            "crash/exit.json",
            "crash/crosvm-crash.log",
        ]
    );
    assert_eq!(
        names
            .iter()
            .filter(|name| name.starts_with("tombstones/"))
            .count(),
        TOMBSTONES
    );
    assert!(
        !names
            .iter()
            .any(|name| name.contains("os_disk") || name.contains("device.json"))
    );
    let left: Vec<&str> = made
        .left_out
        .iter()
        .map(|file| file.name.as_str())
        .collect();
    assert_eq!(
        left,
        ["logs/modem.log", "crash/crosvm-crash-1.dmp", "tombstones"]
    );
    assert_eq!(text(&mut archive, "logs/luz-net.log"), "tcp ***: refused\n");
    assert!(text(&mut archive, "crash/exit.json").ends_with('}'));
    assert_eq!(
        text(&mut archive, "logs/luzd.log"),
        format!("1 device {ID} ended\n")
    );
    let (made, mut archive) = place.bundle(false, true);
    assert_eq!(made.left_out.len(), 2);
    assert_eq!(text(&mut archive, "crash/crosvm-crash-1.dmp"), "MDMP1");
}

#[test]
fn a_running_device_with_a_long_log() {
    let place = Place::new("running");
    let line = format!("{}\n", "x".repeat(1023));
    place.write("logcat.log", line.repeat(9 * 1024) + "half a li");
    let (made, mut archive) = place.bundle(true, false);
    let log = text(&mut archive, "logs/logcat.log");
    assert!(log.ends_with("x\n") && log.len() as u64 <= LOG_BYTES);
    assert_eq!(made.left_out.len(), 1);
    assert_eq!(made.left_out[0].name, "logs/logcat.log");
    assert_eq!(
        made.left_out[0].reason,
        "its first 1 MiB are not in the bundle"
    );
}

#[test]
fn the_runs_that_failed_before() {
    let place = Place::new("failed");
    let runs = [
        "1798100000001",
        "1798100000002",
        "1798100000003",
        "1798100000004",
    ];
    for run in runs {
        fs::create_dir_all(place.0.join("device/failed").join(run)).unwrap();
        place.write(
            &format!("failed/{run}/exit.json"),
            r#"{"reason":"vm_ended"}"#,
        );
        place.write(&format!("failed/{run}/crosvm-crash-1.dmp"), "MDMP1");
    }
    fs::create_dir_all(place.0.join("device/failed/notes")).unwrap();
    place.write("failed/notes/crosvm.log", "of somebody else\n");
    place.write("crosvm-crash-2.dmp", "MDMP2");
    // The proxy of that run, which the device does not have any more.
    place.write(
        "failed/1798100000004/luz-net.log",
        "upstream socks5://203.0.113.9:1080\ntcp 203.0.113.9: refused\n",
    );
    place.write("failed/1798100000004/os_disk.img", "disk");
    let (made, mut archive) = place.bundle(true, false);
    let names: Vec<&str> = made.files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(
        names[..4],
        [
            "failed/1798100000004/luz-net.log",
            "failed/1798100000004/exit.json",
            "failed/1798100000003/exit.json",
            "failed/1798100000002/exit.json",
        ]
    );
    assert_eq!(names.len(), 5, "and the manifest: {names:?}");
    assert_eq!(
        text(&mut archive, "failed/1798100000004/luz-net.log"),
        "upstream socks5://***\ntcp ***: refused\n"
    );
    let left: Vec<&str> = made
        .left_out
        .iter()
        .map(|file| file.name.as_str())
        .collect();
    let copy = "failed/1798100000004/crosvm-crash-1.dmp";
    assert_eq!(left, ["crash/crosvm-crash-2.dmp", copy]);
    let (made, mut archive) = place.bundle(true, true);
    assert!(made.left_out.is_empty());
    assert_eq!(text(&mut archive, copy), "MDMP1");
}

#[test]
fn an_empty_folder_gives_a_bundle() {
    let place = Place::new("empty");
    let (made, _) = place.bundle(false, false);
    assert_eq!(made.files.len(), 1, "the manifest");
    assert!(made.left_out.is_empty());
}
