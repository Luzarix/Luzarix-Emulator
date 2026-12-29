// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzd --background`: the service is no child of the program that starts it (ADR 0050).
#![cfg(windows)]

use std::process::Command;
use std::time::Duration;

use luz_api_client::Client;

const WAIT: Duration = Duration::from_secs(20);

fn luzd(tag: &str) -> (Command, String, std::path::PathBuf) {
    let name = format!("luzd-background-{tag}-{}", std::process::id());
    let (endpoint, root) = (
        format!(r"\\.\pipe\{name}"),
        std::env::temp_dir().join(&name),
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_luzd"));
    command
        .env("LUZD_ENDPOINT", &endpoint)
        .env("LUZD_DATA_DIR", root.join("data"))
        .env("LUZD_CONFIG_DIR", root.join("config"));
    (command, endpoint, root)
}

#[test]
fn the_caller_s_child_ends_and_the_service_answers() {
    let (mut command, endpoint, root) = luzd("runs");
    // The quiet period ends the service when the test does not.
    let ended = command
        .args(["--background", "--quiet-ms", "15000"])
        .status()
        .expect("luzd starts");
    assert!(ended.success());
    let client = Client::connect_to(&endpoint, "test/1", &[], WAIT).expect("the service answers");
    client
        .call("service.shutdown", Some(serde_json::json!({})))
        .expect("it ends");
    std::fs::remove_dir_all(root).ok();
}

#[test]
fn a_wrong_word_starts_no_service() {
    let (mut command, endpoint, _root) = luzd("wrong");
    let ended = command
        .args(["--background", "--listn"])
        .output()
        .expect("luzd starts");
    assert_eq!(ended.status.code(), Some(2));
    assert!(Client::connect_to(&endpoint, "test/1", &[], Duration::from_secs(1)).is_err());
}
