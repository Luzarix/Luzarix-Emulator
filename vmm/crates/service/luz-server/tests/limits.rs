// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `host.check` `limits` (ADR 0046): a row for every profile, the disk's speed only with `refresh`, no file left.
#![cfg(windows)]

mod common;

use std::fs;

use common::{client, service};
use serde_json::json;

#[test]
fn the_check_says_how_many_devices_run_here() {
    let setup = service("limits");
    let cli = client(&setup, "luzctl/0.1.0");
    let first = cli.call("host.check", Some(json!({}))).unwrap();
    let limits = &first["limits"];
    assert!(limits["memory_mib"].as_u64().unwrap() > 1024);
    assert_eq!(limits["profiles"].as_array().unwrap().len(), 4);
    assert!(limits.get("disk_write_mib_s").is_none());
    let measured = cli
        .call("host.check", Some(json!({ "refresh": true })))
        .unwrap();
    assert!(measured["limits"]["disk_write_mib_s"].as_u64().is_some());
    let kept = cli.call("host.check", Some(json!({}))).unwrap();
    assert_eq!(
        kept["limits"]["disk_write_mib_s"],
        measured["limits"]["disk_write_mib_s"]
    );
    let data = &setup.service.dirs.data;
    let left = fs::read_dir(data).unwrap().flatten();
    assert!(
        left.map(|entry| entry.file_name())
            .all(|name| !name.to_string_lossy().ends_with(".tmp"))
    );
}
