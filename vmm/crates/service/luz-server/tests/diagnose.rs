// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `devices.diagnose` (ADR 0045) end to end, with a runtime without VMs: what goes into the bundle, what is masked, and
//! what a device that says nothing leaves out.
#![cfg(windows)]

mod common;

use std::fs::{self, File};
use std::io::Read;

use common::{Setup, client, config, kind, service, state_event};
use luz_api_client::Client;
use serde_json::{Value, json};
use zip::ZipArchive;

fn device(setup: &Setup, cli: &Client) -> std::path::PathBuf {
    let params = json!({ "name": "Phone 1", "config": config() });
    let made = cli.call("devices.create", Some(params));
    let made = made.expect("a device");
    let folder = setup
        .service
        .dirs
        .device(made["id"].as_str().expect("its id"));
    let write = |name: &str, text: &str| fs::write(folder.join(name), text).expect(name);
    write(
        "runtime.jsonl",
        "{\"msg\":\"network: upstream socks5://bob@203.0.113.9:1080\"}\n",
    );
    write(
        "crosvm.log",
        "tcp 203.0.113.9:1080 refused, password=hunter2\n",
    );
    write("crosvm-crash-1.dmp", "MDMP");
    write("os_disk.img", "disk");
    folder
}

fn open(answer: &Value) -> ZipArchive<File> {
    let path = answer["path"].as_str().expect("a path");
    ZipArchive::new(File::open(path).expect("the bundle")).expect("a zip")
}

fn text(zip: &mut ZipArchive<File>, name: &str) -> String {
    let mut text = String::new();
    let mut file = zip.by_name(name).expect(name);
    file.read_to_string(&mut text).expect("text");
    text
}

fn names(answer: &Value, member: &str) -> Vec<String> {
    let entries = answer[member].as_array().expect(member);
    let name = |entry: &Value| entry["name"].as_str().expect("a name").to_string();
    entries.iter().map(name).collect()
}

#[test]
fn a_stopped_device() {
    let setup = service("diagnose");
    let cli = client(&setup, "luzctl/0.1.0");
    device(&setup, &cli);
    let ask = |more: Value| {
        let mut params = json!({ "device": "phone 1" });
        for (name, value) in more.as_object().unwrap() {
            params[name] = value.clone();
        }
        cli.call("devices.diagnose", Some(params))
    };
    let answer = ask(json!({})).unwrap();
    let expected = [
        "versions.json",
        "host.json",
        "config.json",
        "state.json",
        "logs/runtime.jsonl",
        "logs/crosvm.log",
        "manifest.json",
    ];
    assert_eq!(names(&answer, "files"), expected);
    assert_eq!(names(&answer, "left_out"), ["crash/crosvm-crash-1.dmp"]);
    let mut zip = open(&answer);
    assert_eq!(
        text(&mut zip, "logs/crosvm.log"),
        "tcp ***:1080 refused, password=***\n"
    );
    let state: Value = serde_json::from_str(&text(&mut zip, "state.json")).unwrap();
    assert_eq!(state["device"]["state"], "stopped");
    assert_eq!(state["answers"].as_object().unwrap().len(), 1);
    let versions: Value = serde_json::from_str(&text(&mut zip, "versions.json")).unwrap();
    assert_eq!(versions["image"]["version"], "2026.12.6");
    assert_eq!(versions["runtime"]["name"], "fake");

    let answer = ask(json!({ "memory": true, "trace": { "duration_ms": 1000 } })).unwrap();
    assert_eq!(names(&answer, "left_out"), ["trace"]);
    assert_eq!(answer["left_out"][0]["reason"], "the device is not running");
    assert_eq!(text(&mut open(&answer), "crash/crosvm-crash-1.dmp"), "MDMP");
    let refused = ask(json!({ "trace": { "duration_ms": 999 } }));
    assert_eq!(kind(refused), "invalid_params");
    let nobody = cli.call("devices.diagnose", Some(json!({ "device": "nobody" })));
    assert_eq!(kind(nobody), "not_found");
}

/// The device goes through it without a document that has its address (ADR 0049).
#[test]
fn a_proxy_of_the_list() {
    let setup = service("diagnose-listed");
    let cli = client(&setup, "luzctl/0.1.0");
    let folder = device(&setup, &cli);
    let url = "socks5://customer-71:s3ss10n@gate.example.net:1081";
    let added = cli.call("proxies.add", Some(json!({ "url": url, "name": "Berlin" })));
    added.expect("a proxy");
    let line = "gate.example.net (203.0.113.7:1081) refused customer-71 with s3ss10n\n";
    fs::write(folder.join("crosvm.log"), line).expect("the log");
    let answer = cli.call("devices.diagnose", Some(json!({ "device": "Phone 1" })));
    let mut zip = open(&answer.unwrap());
    let shown = text(&mut zip, "logs/crosvm.log");
    assert_eq!(shown, "*** (***) refused *** with ***\n");
}

#[test]
fn a_running_device() {
    let setup = service("diagnose-running");
    let cli = client(&setup, "luzctl/0.1.0");
    let folder = device(&setup, &cli);
    cli.call("devices.start", Some(json!({ "device": "Phone 1" })))
        .unwrap();
    state_event(&cli, "running");
    // The last line is being written.
    fs::write(folder.join("logcat.log"), "one\nhalf a li").unwrap();
    let params = json!({ "device": "Phone 1", "trace": { "duration_ms": 1000 } });
    let answer = cli.call("devices.diagnose", Some(params)).unwrap();
    let mut zip = open(&answer);
    assert_eq!(text(&mut zip, "logs/logcat.log"), "one\n");
    let state: Value = serde_json::from_str(&text(&mut zip, "state.json")).unwrap();
    assert_eq!(state["answers"].as_object().unwrap().len(), 6);
    assert!(names(&answer, "left_out").contains(&"trace".to_string()));
}
