// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `image recipe` from the command line (ADR 0033): the example is written without a service, checked and built; a
//! refused recipe names its lines; a build ends with the command (Ctrl-C).
#![cfg(windows)]

mod common;

use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{Setup, json, luzctl, service};

fn layer_folders(setup: &Setup) -> usize {
    fs::read_dir(setup.root.join("data").join("layers")).map_or(0, |entries| entries.count())
}

#[test]
fn the_example_is_written_checked_and_built() {
    let setup = service("recipe");
    let folder = setup.root.join("mine");
    let shown = folder.display().to_string();
    let nobody = Setup {
        root: setup.root.join("nobody"),
        endpoint: r"\\.\pipe\luzctl-test-nobody".into(),
    };
    let (code, text) = luzctl(&nobody, &format!("image recipe init {shown}"));
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        luzctl(&nobody, &format!("image recipe init {shown}")).0,
        5,
        "nothing is written over"
    );

    let (code, text) = luzctl(&setup, &format!("image recipe check {shown}"));
    assert_eq!(code, 0, "{text}");
    for expected in [
        "My image can be built",
        "scripts/first-start.sh",
        "settings",
    ] {
        assert!(text.contains(expected), "no {expected} in {text}");
    }
    let (code, text) = luzctl(&setup, &format!("image recipe build {shown} --name Mine"));
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("build") && text.contains("mine"), "{text}");
    assert_eq!(json(&setup, "layers list")["layers"][0]["id"], "mine");
}

#[test]
fn a_refused_recipe_names_its_lines() {
    let setup = service("recipe-refused");
    let folder = setup.root.join("broken");
    fs::create_dir_all(&folder).expect("folder");
    let recipe = "{\n\"luz_recipe\": \"1.0\",\n\"name\": \"x\",\n\"properties\": {\n\"ro.product.model\": \"y\" } }";
    fs::write(folder.join("recipe.json"), recipe).expect("recipe");
    let file = folder.join("recipe.json").display().to_string();
    let line = "recipe.json:5: properties";
    let (code, text) = luzctl(&setup, &format!("image recipe check {file}"));
    assert_eq!(code, 2, "{text}");
    assert!(
        text.contains(line) && text.contains("cannot be built"),
        "{text}"
    );
    let (code, text) = luzctl(&setup, &format!("--json image recipe check {file}"));
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("\"line\": 5"), "{text}");
    let (code, text) = luzctl(&setup, &format!("image recipe build {file}"));
    assert_eq!(code, 2, "{text}");
    assert!(text.contains(line), "{text}");
    assert_eq!(layer_folders(&setup), 0);
    let none = setup.root.join("none").display().to_string();
    assert_eq!(luzctl(&setup, &format!("image recipe check {none}")).0, 2);
}

#[test]
fn a_build_ends_with_the_command() {
    let setup = service("recipe-end");
    let folder = setup.root.join("large");
    fs::create_dir_all(&folder).expect("folder");
    let recipe = "{ \"luz_recipe\": \"1.0\", \"name\": \"Large\",
        \"files\": [ { \"from\": \"a.bin\", \"to\": \"/product/media/a.bin\" } ] }";
    fs::write(folder.join("recipe.json"), recipe).expect("recipe");
    let file = File::create(folder.join("a.bin")).expect("file");
    file.set_len(1 << 30).expect("size");
    let shown = folder.display().to_string();
    let mut command = Command::new(env!("CARGO_BIN_EXE_luzctl"))
        .args(["image", "recipe", "build", &shown])
        .env("LUZD_ENDPOINT", &setup.endpoint)
        .stderr(Stdio::piped())
        .spawn()
        .expect("luzctl runs");
    let mut lines = BufReader::new(command.stderr.take().expect("stderr")).lines();
    let read = lines.find(|line| line.as_ref().is_ok_and(|l| l.starts_with("read")));
    assert!(read.is_some(), "the files are read");
    command.kill().expect("the command ends");
    command.wait().expect("the command ended");

    // The folder of the layer goes away with the build.
    let deadline = Instant::now() + Duration::from_secs(60);
    while layer_folders(&setup) > 0 {
        assert!(Instant::now() < deadline, "the build goes on");
        std::thread::sleep(Duration::from_millis(50));
    }
    let cancel = format!("--json image recipe check {shown}");
    assert_eq!(luzctl(&setup, &cancel).0, 0);
    assert!(
        json(&setup, "layers list")["layers"]
            .as_array()
            .is_some_and(Vec::is_empty)
    );
}
