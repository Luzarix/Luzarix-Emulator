// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use std::io::Read;

use super::*;

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("luz-bundle-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    folder
}

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn text(archive: &mut zip::ZipArchive<File>, name: &str) -> String {
    let mut text = String::new();
    let mut file = archive.by_name(name).unwrap();
    file.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn the_manifest_names_every_file() {
    let folder = folder("manifest");
    let mut bundle = Bundle::begin(&folder, "Phone: 1/2", at(1_766_562_149)).unwrap();
    bundle.add("logs/a.log", b"abc").unwrap();
    bundle
        .add_document("versions.json", &json!({ "service": "0.1.0" }))
        .unwrap();
    bundle.leave_out("crash/x.dmp", "it is memory");
    let part = fs::read_dir(&folder).unwrap().next().unwrap().unwrap();
    assert!(part.path().extension().is_some_and(|end| end == "part"));
    let made = bundle.finish().unwrap();
    assert!(made.path.ends_with("Phone--1-2-20251224-074229.zip"));
    assert_eq!(made.size_bytes, fs::metadata(&made.path).unwrap().len());
    let names: Vec<&str> = made.files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["logs/a.log", "versions.json", "manifest.json"]);
    let mut archive = zip::ZipArchive::new(File::open(&made.path).unwrap()).unwrap();
    assert_eq!(archive.len(), 3);
    assert_eq!(text(&mut archive, "logs/a.log"), "abc");
    let manifest: Value = serde_json::from_str(&text(&mut archive, "manifest.json")).unwrap();
    let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(
        manifest["files"][0],
        json!({ "name": "logs/a.log", "size_bytes": 3, "sha256": sum })
    );
    assert_eq!(manifest["left_out"][0]["name"], "crash/x.dmp");
    drop(archive);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_newest_ten_stay() {
    let folder = folder("kept");
    let make = |second| {
        let bundle = Bundle::begin(&folder, "Phone", at(second)).unwrap();
        bundle.finish().unwrap().path
    };
    let (first, twin) = (make(5), make(5));
    assert!(twin.ends_with("Phone-19700101-000005-2.zip"));
    let set_time = |path: &Path, second| {
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(at(second)).unwrap();
    };
    set_time(&first, 10);
    set_time(&twin, 20);
    fs::write(folder.join("notes.txt"), "the user's").unwrap();
    let part = folder.join("Phone-19700101-000001.part");
    fs::write(&part, "").unwrap();
    set_time(&part, 1);
    for second in 100..109 {
        make(second);
    }
    assert!(!first.exists() && twin.exists() && !part.exists());
    // The ten and the file that is none of ours.
    assert_eq!(fs::read_dir(&folder).unwrap().count(), KEPT + 1);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_bundle_that_is_given_up_leaves_nothing() {
    let folder = folder("dropped");
    let mut bundle = Bundle::begin(&folder, "\u{442}\u{435}\u{43b}", at(0)).unwrap();
    bundle.add("a", b"b").unwrap();
    drop(bundle);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    assert_eq!(file_name("..."), "device");
    assert_eq!(
        file_name("\u{442}\u{435}\u{43b} 1"),
        "\u{442}\u{435}\u{43b}-1"
    );
    fs::remove_dir_all(folder).unwrap();
}
