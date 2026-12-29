// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A lost GPU (ADR 0021): a device that ended with `gpu_lost` after its boot is started again by the service, with
//! the cause and the restart in `device.state` (older clients: `compat.rs`).
#![cfg(windows)]

mod common;

use std::fs;
use std::time::Duration;

use common::{WAIT, client, config, service, state_event};
use luz_library::paths::DataDirs;
use luz_runner::fake::GPU_LOSS_FILE;
use serde_json::json;

#[test]
fn a_device_that_lost_the_gpu_is_started_again_by_the_service() {
    let setup = service("gpuloss");
    let cli = client(&setup, "luzctl/0.1.0");
    let info = cli
        .call(
            "devices.create",
            Some(json!({ "name": "Phone", "config": config() })),
        )
        .unwrap();
    let folder = DataDirs::under(&setup.root).device(info["id"].as_str().unwrap());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(GPU_LOSS_FILE), "").unwrap();
    cli.call("devices.start", Some(json!({ "device": "Phone" })))
        .unwrap();
    let stopped = state_event(&cli, "stopped");
    assert_eq!(stopped["cause"], "gpu_lost");
    assert!(stopped.get("by").is_none());
    let (_, starting) = cli
        .wait_for(WAIT + Duration::from_secs(5), |event, params| {
            event == "device.state" && params["state"] == "starting"
        })
        .expect("the service's restart");
    assert_eq!(
        starting["restart"],
        json!({ "attempt": 1, "of": 3, "after_ms": 5000 })
    );
    assert!(starting.get("by").is_none());
    state_event(&cli, "running");
    let info = cli
        .call("devices.get", Some(json!({ "device": "Phone" })))
        .unwrap();
    assert_eq!(info["started_by"], "luzctl");
    cli.call("devices.kill", Some(json!({ "device": "Phone" })))
        .unwrap();
}
