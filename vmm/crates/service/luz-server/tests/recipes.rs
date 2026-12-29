// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Layers from a recipe over the service's endpoint (ADR 0033): the check, the build, cancelling it, and which devices
//! may have the layer.
#![cfg(windows)]

mod common;

use std::fs::{self, File};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use common::{Setup, kind, service};
use luz_api_client::Client;
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(60);
const EVENTS: [&str; 2] = ["layer.add_progress", "layer.added"];
const FILES: &str = r#""files": [ { "from": "a.txt", "to": "/product/media/a.txt" } ]"#;

fn client(setup: &Setup, name: &str) -> Client {
    Client::connect_to(&setup.endpoint, name, &EVENTS, WAIT).expect("client")
}

/// An image whose devices can have layers.
fn image(setup: &Setup, id: &str, features: &str) {
    let folder = setup.root.join("images").join(id);
    fs::create_dir_all(&folder).expect("image folder");
    let pack = format!(
        r#"{{"kind":"image","version":"2026.12.9","platform":{{"arch":"x86_64"}},
        "android":{{"version":"17","api_level":37,"variant":"luz","features":[{features}]}},"files":[{{"size_bytes":1}}]}}"#
    );
    fs::write(folder.join("pack.json"), pack).expect("pack");
}

/// The folder of a recipe with `members` and the file `a.txt`.
fn recipe(setup: &Setup, name: &str, members: &str) -> PathBuf {
    let folder = setup.root.join(name);
    fs::create_dir_all(&folder).expect("recipe folder");
    let text = format!("{{\n\"luz_recipe\": \"1.0\",\n\"name\": \"{name}\",\n{members}\n}}");
    fs::write(folder.join("recipe.json"), text).expect("recipe");
    fs::write(folder.join("a.txt"), "a").expect("file");
    folder
}

fn layer_folders(setup: &Setup) -> usize {
    fs::read_dir(setup.root.join("data").join("layers")).map_or(0, |entries| entries.count())
}

#[test]
fn a_wrong_recipe_is_refused_with_its_lines() {
    let setup = service("recipe-refused");
    let cli = client(&setup, "luzctl/0.1.0");
    let broken = recipe(
        &setup,
        "broken",
        "\"files\": [\n{ \"from\": \"b.txt\", \"to\": \"/system/x\" } ]",
    );
    let report = cli
        .call("layers.check", Some(json!({ "path": broken })))
        .unwrap();
    let lines: Vec<&Value> = report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["line"])
        .collect();
    assert_eq!(lines, [5, 5], "{report}");
    let refused = cli
        .call("layers.build", Some(json!({ "path": broken })))
        .unwrap_err();
    assert_eq!(refused.kind, "invalid_params");
    let detail = refused.error.unwrap()["data"]["detail"].to_string();
    assert!(
        detail.contains("recipe.json:5: files[0].to: /system/x"),
        "{detail}"
    );
    fs::write(broken.join("recipe.json"), "{\n\"luz\": 1\n}").unwrap();
    let report = cli
        .call("layers.check", Some(json!({ "path": broken })))
        .unwrap();
    assert_eq!(report["problems"][0]["line"], 2);
    for path in [setup.root.join("none"), PathBuf::from("broken")] {
        assert_eq!(
            kind(cli.call("layers.check", Some(json!({ "path": path })))),
            "invalid_params"
        );
    }
    let missing = json!({ "path": broken, "image": "android-99" });
    fs::write(
        broken.join("recipe.json"),
        format!("{{\"luz_recipe\":\"1.0\",\"name\":\"x\",{FILES}}}"),
    )
    .unwrap();
    fs::write(broken.join("a.txt"), "a").unwrap();
    let report = cli.call("layers.check", Some(missing)).unwrap();
    assert_eq!(report["problems"][0]["member"], "image");
    assert_eq!(
        layer_folders(&setup),
        0,
        "nothing is left of a refused recipe"
    );
}

#[test]
fn a_recipe_becomes_a_layer() {
    let setup = service("recipe");
    let cli = client(&setup, "luzctl/0.1.0");
    let good = recipe(&setup, "My image", FILES);
    let layer = cli
        .call("layers.build", Some(json!({ "path": good })))
        .unwrap();
    assert_eq!(
        (&layer["id"], &layer["kind"]),
        (&json!("my-image"), &json!("files"))
    );
    assert_eq!(layer["recipe"], json!({ "removed": [], "setup": [] }));
    let last = cli.wait_for(WAIT, |event, params| {
        event == "layer.add_progress" && params["stage"] == "build" && params["percent"] == 100
    });
    assert_eq!(last.expect("progress").1["path"], json!(good));
    assert!(
        cli.wait_for(WAIT, |event, _| event == "layer.added")
            .is_some()
    );
    let again = json!({ "path": good, "name": "Other" });
    assert_eq!(
        cli.call("layers.build", Some(again)).unwrap()["id"],
        "other"
    );
    let listed = cli.call("layers.list", None).unwrap();
    assert_eq!(listed["layers"].as_array().unwrap().len(), 2);
    assert_eq!(layer_folders(&setup), 2);
}

#[test]
fn a_device_gets_all_of_a_recipe_or_none() {
    let setup = service("recipe-device");
    image(&setup, "older", "\"layers\"");
    image(&setup, "current", "\"layers\",\"layer_setup\"");
    let cli = client(&setup, "luzctl/0.1.0");
    let files = recipe(&setup, "files", FILES);
    let setup_too = recipe(
        &setup,
        "setup",
        &format!("{FILES}, \"properties\": {{ \"debug.a\": \"1\" }}"),
    );
    for path in [&files, &setup_too] {
        let layer = cli
            .call(
                "layers.build",
                Some(json!({ "path": path, "image": "older" })),
            )
            .unwrap();
        assert_eq!(layer["api_level"], 37);
        assert_eq!(layer["recipe"]["image"], "older");
    }
    let create = |image: &str, layer: &str| {
        let config = json!({ "luz_config": "1.2", "profile": "testing", "image": { "id": image }, "layers": [layer] });
        cli.call(
            "devices.create",
            Some(json!({ "name": format!("{image} {layer}"), "config": config })),
        )
    };
    assert!(create("older", "files").is_ok());
    let refused = create("older", "setup").unwrap_err();
    assert_eq!(refused.kind, "not_supported");
    assert_eq!(refused.error.unwrap()["data"]["detail"], "config.layers");
    assert!(create("current", "setup").is_ok());
    let refresh = json!({ "layer": "files", "device": "older files" });
    assert_eq!(
        kind(cli.call("layers.refresh", Some(refresh))),
        "invalid_params"
    );
    // An image that cannot mount layers at all.
    let report = cli.call(
        "layers.check",
        Some(json!({ "path": files, "image": "android-17-x86_64-luz" })),
    );
    assert_eq!(report.unwrap()["problems"][0]["member"], "image");
}

/// A recipe that takes a while: one file of a gigabyte.
fn large(setup: &Setup) -> PathBuf {
    let folder = recipe(setup, "large", FILES);
    let file = File::create(folder.join("a.txt")).expect("file");
    file.set_len(1 << 30).expect("size");
    folder
}

/// Starts building the large recipe on a thread of its own and waits until its files are read.
fn building(setup: &Setup, path: &PathBuf, watcher: &Client) -> thread::JoinHandle<String> {
    let asking = client(setup, "luzctl/0.1.0");
    let params = json!({ "path": path });
    let call = thread::spawn(move || kind(asking.call("layers.build", Some(params))));
    let read =
        |event: &str, params: &Value| event == "layer.add_progress" && params["stage"] == "read";
    watcher.wait_for(WAIT, read).expect("the files are read");
    call
}

#[test]
fn a_build_is_cancelled_also_while_it_waits() {
    let setup = service("recipe-cancel");
    let watcher = client(&setup, "watcher/1");
    let (path, next) = (large(&setup), recipe(&setup, "next", FILES));
    let call = building(&setup, &path, &watcher);
    assert_eq!(
        kind(watcher.call("layers.build", Some(json!({ "path": path })))),
        "busy"
    );
    let waiting = client(&setup, "waiting/1");
    let params = json!({ "path": next });
    let cancel = params.clone();
    let queued = thread::spawn(move || kind(waiting.call("layers.build", Some(params))));
    let deadline = Instant::now() + WAIT;
    // `not_found` until the call has arrived.
    while kind(watcher.call("layers.build_cancel", Some(cancel.clone()))) == "not_found" {
        assert!(Instant::now() < deadline, "the second build never came");
    }
    assert_eq!(queued.join().unwrap(), "cancelled");
    watcher
        .call("layers.build_cancel", Some(json!({ "path": path })))
        .unwrap();
    assert_eq!(call.join().unwrap(), "cancelled");
    assert_eq!(layer_folders(&setup), 0);
}

#[test]
fn a_build_ends_with_its_connection() {
    let setup = service("recipe-gone");
    let watcher = client(&setup, "watcher/1");
    let path = large(&setup);
    let mut asking = std::process::Command::new(std::env::current_exe().unwrap());
    let asking = asking
        .args(["--exact", "asks_and_is_ended", "--ignored"])
        .env("LUZ_TEST_ENDPOINT", &setup.endpoint)
        .env("LUZ_TEST_RECIPE", &path)
        .stdout(std::process::Stdio::null());
    let mut child = asking.spawn().unwrap();
    let read =
        |event: &str, params: &Value| event == "layer.add_progress" && params["stage"] == "read";
    watcher.wait_for(WAIT, read).expect("the files are read");
    child.kill().unwrap();
    child.wait().unwrap();
    let deadline = Instant::now() + WAIT;
    while setup.service.builds.any() {
        assert!(Instant::now() < deadline, "the build goes on");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(layer_folders(&setup), 0);
}

/// Not a test of its own: the client of [`a_build_ends_with_its_connection`].
#[test]
#[ignore = "run by another test"]
fn asks_and_is_ended() {
    let Ok(endpoint) = std::env::var("LUZ_TEST_ENDPOINT") else {
        return;
    };
    let path = std::env::var("LUZ_TEST_RECIPE").unwrap();
    let client = Client::connect_to(&endpoint, "luzctl/0.1.0", &[], WAIT).unwrap();
    let _ = client.call("layers.build", Some(json!({ "path": path })));
}
