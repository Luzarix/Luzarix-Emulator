// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The Visual C++ runtime row of `host.check` (ADR 0026), end to end with the fake runtime.
#![cfg(windows)]

mod common;

use common::{client, service};
use serde_json::json;

#[test]
fn the_host_check_reports_the_visual_cpp_runtime() {
    let setup = service("vc-runtime");
    let cli = client(&setup, "luzctl/0.1.0");
    let report = cli.call("host.check", Some(json!({}))).unwrap();
    let row = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "vc_runtime")
        .cloned()
        .expect("vc_runtime row");
    let status = row["status"].as_str().unwrap();
    assert!(["ok", "blocker", "unknown"].contains(&status), "{row}");
    assert!(row["message"].as_str().unwrap().contains("Visual C++"));
    if status != "ok" {
        // A blocker tells what to do, with Microsoft's own download.
        assert!(row["hint"].as_str().unwrap().contains("aka.ms"));
    }
}
