// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `images prepare` from the command line (ADR 0029): the disk is made, used, refused where it cannot be and deleted;
//! a preparation ends with the command (Ctrl-C).
#![cfg(windows)]

mod common;

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{json, luzctl, service};
use luz_runner::fake::START_FILE;

const IMAGE: &str = "android-17-x86_64-luz";

#[test]
fn an_image_is_prepared_once() {
    let setup = service("prepare");
    let (code, text) = luzctl(&setup, &format!("images prepare {IMAGE}"));
    assert_eq!(code, 0, "{text}");
    for expected in ["boot", "settle", "stop", "keep", "prepared"] {
        assert!(text.contains(expected), "no {expected} in {text}");
    }
    let listed = json(&setup, "images list");
    assert!(listed["images"][0]["prepared"]["size_bytes"].is_u64());
    let create = format!("devices create A --image {IMAGE}");
    assert_eq!(json(&setup, &create)["prepared"], true);
    let plain = format!("devices create B --image {IMAGE} --plain-image");
    assert!(json(&setup, &plain)["prepared"].is_null());

    let delete = format!("images prepare {IMAGE} --delete");
    let deleted = format!("deleted the prepared disk of {IMAGE}");
    assert_eq!(luzctl(&setup, &delete), (0, deleted));
    assert_eq!(luzctl(&setup, &delete).0, 4);
    assert_eq!(
        luzctl(&setup, &format!("images prepare {IMAGE} --cancel")).0,
        4
    );
    assert_eq!(luzctl(&setup, "images prepare android-99").0, 4);
}

#[test]
fn a_preparation_ends_with_the_command() {
    let setup = service("prepare-end");
    let folder = setup.root.join("images").join(IMAGE);
    fs::write(folder.join(START_FILE), "never").expect("start file");
    let mut command = Command::new(env!("CARGO_BIN_EXE_luzctl"))
        .args(["images", "prepare", IMAGE])
        .env("LUZD_ENDPOINT", &setup.endpoint)
        .stderr(Stdio::piped())
        .spawn()
        .expect("luzctl runs");
    let mut first = String::new();
    BufReader::new(command.stderr.take().expect("stderr"))
        .read_line(&mut first)
        .expect("progress");
    assert!(first.starts_with("boot"), "{first}");
    command.kill().expect("the command ends");
    command.wait().expect("the command ended");

    // The next one is refused as long as the first goes on, which nobody but its lost connection ends.
    fs::remove_file(folder.join(START_FILE)).expect("no start file");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match luzctl(&setup, &format!("images prepare {IMAGE}")) {
            (0, _) => break,
            (code, text) => assert_eq!(code, 9, "{text}"),
        }
        assert!(Instant::now() < deadline, "the preparation goes on");
        std::thread::sleep(Duration::from_millis(50));
    }
}
