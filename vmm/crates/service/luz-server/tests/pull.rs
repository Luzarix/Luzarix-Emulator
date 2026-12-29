// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Downloads through the service's endpoint from a loopback release (ADR 0028): the catalog, a runtime pack devices
//! start with at once, an image, one pull per item, a cancel, refusals.
#![cfg(windows)]

mod common;

use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use common::{Setup, WAIT, kind, service_with};
use luz_api_client::Client;
use luz_fetch::loopback::release::{Pack, Packing, asset_path, content, publish};
use luz_fetch::loopback::{Server, TestKey};
use luz_library::downloads::Downloads;
use luz_library::paths::DataDirs;
use luz_library::runtimes::RuntimeSource;
use serde_json::{Value, json};

const IMAGE: &str = "android-17-x86_64-pulled";
const EVENTS: [&str; 3] = ["pull.progress", "image.added", "image.removed"];

fn runtime(version: &'static str) -> Pack {
    Pack {
        kind: "runtime",
        id: "runtime-windows-x86_64",
        version,
        files: vec![
            ("crosvm.exe", content(4000, 5), Packing::Zstd),
            ("luz-net.exe", content(2000, 6), Packing::Plain),
        ],
    }
}

fn image() -> Pack {
    Pack {
        kind: "image",
        id: IMAGE,
        version: "2026.12.9",
        files: vec![
            ("kernel", content(60_000, 1), Packing::Plain),
            ("img/super.img", content(20_000, 9), Packing::Parts(700)),
        ],
    }
}

/// A service on a machine without a runtime pack whose downloads come from a release of `packs` on `server`.
fn clean_machine(tag: &str, server: &Server, packs: &[Pack]) -> Setup {
    let key = TestKey::new(7);
    let source = publish(server, &key, packs, &|_| {});
    let trusted = json!({ "download": { "source": source, "trusted_keys": [key.public_line()] } });
    service_with(tag, |root, settings| {
        let dirs = DataDirs::under(root);
        settings.pack = RuntimeSource::Installed(Downloads::runtime_packs_dir(&dirs.data));
        fs::create_dir_all(&dirs.config).expect("config folder");
        fs::write(dirs.config.join("settings.json"), trusted.to_string()).expect("settings");
    })
}

fn client(setup: &Setup) -> Client {
    Client::connect_to(&setup.endpoint, "luzctl/0.1.0", &EVENTS, WAIT).expect("client")
}

/// The stages `pull.progress` names for `item`, in order, until its install is done.
fn stages(client: &Client, item: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    loop {
        let (event, params) = client.next_event(WAIT).expect("the pull's last event");
        if event != "pull.progress" || params["item"] != item {
            continue;
        }
        assert!(params["bytes"].as_u64() <= params["total"].as_u64());
        let stage = params["stage"].as_str().unwrap_or_default().to_string();
        let done = stage == "install" && params["percent"] == 100;
        if seen.last() != Some(&stage) {
            seen.push(stage);
        }
        if done {
            return seen;
        }
    }
}

#[test]
fn a_clean_machine_gets_a_runtime_and_an_image() {
    let server = Server::start();
    let setup = clean_machine("first-run", &server, &[runtime("0.1.0"), image()]);
    let client = client(&setup);
    let info = client.call("service.info", None).unwrap();
    let images_dir = setup.root.join("images").to_string_lossy().into_owned();
    assert_eq!(
        (&info["images_dir"], &info["problems"]),
        (&json!(images_dir), &json!([]))
    );
    let empty = client.call("runtime.list", None).unwrap();
    assert_eq!(empty, json!({ "runtimes": [] }));

    let catalog = client.call("catalog.list", Some(json!({}))).unwrap();
    assert_eq!(
        (&catalog["release"], &catalog["channel"]),
        (&json!("0.1.0"), &json!("dev"))
    );
    let items = catalog["items"].as_array().unwrap();
    assert!(items.iter().all(|item| item["installed"] == false));
    assert_eq!(items[1]["requires_runtime"], "0.1.0");

    let pulled = client.call("runtime.pull", Some(json!({}))).unwrap();
    assert_eq!(
        (&pulled["version"], &pulled["in_use"]),
        (&json!("0.1.0"), &json!(true))
    );
    assert_eq!(
        stages(&client, "runtime-windows-x86_64@0.1.0"),
        ["manifest", "download", "unpack", "install"]
    );
    let folder = Path::new(pulled["path"].as_str().unwrap());
    assert_eq!(
        fs::read(folder.join("crosvm.exe")).unwrap(),
        content(4000, 5)
    );
    let list = client.call("runtime.list", None).unwrap();
    assert_eq!(
        list["in_use"],
        json!({ "origin": "installed", "path": pulled["path"], "version": "0.1.0" })
    );

    let params = json!({ "image": IMAGE });
    let info = client.call("images.pull", Some(params.clone())).unwrap();
    assert_eq!(
        (&info["id"], &info["version"], &info["source"]),
        (&json!(IMAGE), &json!("2026.12.9"), &json!("catalog"))
    );
    let added = client.wait_for(WAIT, |event, _| event == "image.added");
    assert_eq!(added.unwrap().1["id"], IMAGE);
    // Installed: the same answer without another download, and the kept catalog says so.
    let before = server.seen().len();
    assert_eq!(client.call("images.pull", Some(params)).unwrap(), info);
    let catalog = client.call("catalog.list", Some(json!({}))).unwrap();
    assert!(
        catalog["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["installed"] == true)
    );
    assert_eq!(server.seen().len(), before);
}

#[test]
fn the_runtime_in_use_follows_a_pull() {
    let server = Server::start();
    let setup = clean_machine("newest", &server, &[runtime("0.1.9"), runtime("0.1.10")]);
    let client = client(&setup);
    let pull = |version: &str| {
        let params = json!({ "version": version });
        client.call("runtime.pull", Some(params)).unwrap()
    };
    assert_eq!(pull("0.1.10")["in_use"], true);
    assert_eq!(
        pull("0.1.9")["in_use"],
        false,
        "an older pack is kept, not used"
    );
    let list = client.call("runtime.list", None).unwrap();
    let versions: Vec<&Value> = list["runtimes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["version"])
        .collect();
    assert_eq!(versions, ["0.1.10", "0.1.9"]);
    assert_eq!(list["in_use"]["version"], "0.1.10");
}

#[test]
fn one_pull_per_item_and_a_cancel() {
    let server = Server::start();
    let setup = clean_machine("cancel", &server, &[image()]);
    let item = format!("{IMAGE}@2026.12.9");
    let kernel = asset_path(&format!("{IMAGE}-2026.12.9.kernel"));
    server.slow(&kernel, Duration::from_millis(50));
    let watcher = client(&setup);
    let cancel = |item: &str| kind(watcher.call("pull.cancel", Some(json!({ "item": item }))));
    assert_eq!(cancel(&item), "not_found", "nothing is pulled yet");
    let endpoint = setup.endpoint.clone();
    let pull = thread::spawn(move || {
        let client = Client::connect_to(&endpoint, "luzctl/0.1.0", &[], WAIT).expect("client");
        kind(client.call("images.pull", Some(json!({ "image": IMAGE }))))
    });
    let started = watcher.wait_for(WAIT, |event, params| {
        event == "pull.progress" && params["stage"] == "download"
    });
    assert_eq!(started.unwrap().1["kind"], "image");
    let params = json!({ "image": IMAGE });
    assert_eq!(
        kind(watcher.call("images.pull", Some(params.clone()))),
        "busy"
    );
    assert_eq!(cancel(&item), "");
    assert_eq!(pull.join().unwrap(), "cancelled");
    let images = watcher.call("images.list", None).unwrap();
    assert_eq!(
        images["images"].as_array().unwrap().len(),
        1,
        "only the image that was there"
    );

    server.slow(&kernel, Duration::ZERO);
    let info = watcher.call("images.pull", Some(params)).unwrap();
    assert_eq!(info["id"], IMAGE);
    let resumed = server
        .seen()
        .into_iter()
        .any(|(path, range)| path == kernel && range.is_some());
    assert!(
        resumed,
        "the second pull goes on where the first one stopped"
    );
}

#[test]
fn what_the_release_lacks_or_does_not_sign_is_refused() {
    let server = Server::start();
    let setup = clean_machine("refused", &server, &[image()]);
    let client = client(&setup);
    let image_of = |id: &str| client.call("images.pull", Some(json!({ "image": id })));
    assert_eq!(kind(image_of("android-99-x86_64-luz")), "not_found");
    assert_eq!(
        kind(client.call("runtime.pull", Some(json!({})))),
        "not_found"
    );
    server.put(
        &asset_path(&format!("{IMAGE}-2026.12.9.kernel")),
        content(60_000, 2),
    );
    let error = image_of(IMAGE).unwrap_err();
    assert_eq!(error.kind, "download");
    let detail = error.error.unwrap()["data"].to_string();
    assert!(detail.contains("2026.12.9.kernel"), "{detail}");
    server.put(&asset_path("catalog.json"), b"{}".to_vec());
    let refreshed = client.call("catalog.list", Some(json!({ "refresh": true })));
    assert_eq!(kind(refreshed), "download");
}
