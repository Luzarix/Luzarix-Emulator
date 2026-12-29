// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Images made of a user's system image and an installed one (ADR 0047), over the service's real endpoint: what an import
//! refuses, and what an image without the agent cannot do. The crate `luz-images` tests the import itself.
#![cfg(windows)]

mod common;

use std::fs;
use std::path::Path;

use common::{client, config, service_with, state_event};
use luz_api_client::Client;
use serde_json::{Value, json};

const BASE: &str = "android-17-x86_64-luz";
const MADE: &str = "my-android";

/// An installed image made of [`BASE`], as an import leaves it; `features`: what was found in it.
fn made(root: &Path, id: &str, features: &Value) {
    let folder = root.join("images").join(id);
    fs::create_dir_all(&folder).expect("image folder");
    let pack = json!({ "kind": "image", "version": "1.0", "platform": { "arch": "x86_64" },
        "android": { "version": "17", "api_level": 37, "variant": "imported", "features": features },
        "made_of": { "base": BASE, "base_version": "2026.12.6", "system": "system.img", "build": "CP2A",
            "notes": ["no clipboard"] },
        "files": [{ "size_bytes": 1 }] });
    fs::write(folder.join("pack.json"), pack.to_string()).expect("pack");
    fs::write(folder.join("imported.json"), "{}").expect("marker");
}

/// The kind of the refusal and its detail.
fn refused(cli: &Client, method: &str, params: Value) -> (String, String) {
    let (kind, detail, _) = refusal(cli, method, params);
    (kind, detail)
}

/// The same with the message.
fn refusal(cli: &Client, method: &str, params: Value) -> (String, String, String) {
    let error = cli.call(method, Some(params)).expect_err("refused");
    let detail = error.error.as_ref().map(|e| e["data"]["detail"].clone());
    let detail = detail.as_ref().and_then(Value::as_str).unwrap_or_default();
    (error.kind, detail.to_string(), error.message)
}

#[test]
fn an_import_over_a_base_says_what_is_wrong() {
    let setup = service_with("system-import", |root, _| made(root, MADE, &json!([])));
    let cli = client(&setup, "luzctl/0.1.0");
    let file = setup.root.join("system.img");
    fs::write(&file, vec![0u8; 8192]).unwrap();
    let import = |base: &str| {
        let params = json!({ "path": &file, "base": base, "check_boot": false });
        refusal(&cli, "images.import", params)
    };
    let (kind, detail, _) = import("android-99");
    assert_eq!((kind.as_str(), detail.as_str()), ("not_found", "base"));
    let (kind, _, message) = import(MADE);
    assert_eq!(kind, "invalid_params");
    assert!(
        message.contains(&format!("name its base `{BASE}`")),
        "{message}"
    );
    // The image of these tests has no files: a base has to be whole.
    let (kind, _, message) = import(BASE);
    assert_eq!(kind, "invalid_params");
    assert!(
        message.contains(&format!(": the base `{BASE}` has no ")),
        "{message}"
    );
    let alone = json!({ "path": &file, "check_boot": false });
    let (kind, detail, message) = refusal(&cli, "images.import", alone);
    assert_eq!((kind.as_str(), detail.as_str()), ("invalid_params", "base"));
    assert!(
        message.contains("a system image alone needs `base`"),
        "{message}"
    );
    // Nothing is left of what was refused, and the base is free again.
    assert_eq!(fs::read_dir(setup.root.join("images")).unwrap().count(), 2);
    cli.call("images.delete", Some(json!({ "image": MADE })))
        .unwrap();
    cli.call("images.delete", Some(json!({ "image": BASE })))
        .unwrap();
}

#[test]
fn a_base_stays_while_images_are_made_of_it() {
    let setup = service_with("system-base", |root, _| made(root, MADE, &json!([])));
    let cli = client(&setup, "luzctl/0.1.0");
    let info = cli
        .call("images.info", Some(json!({ "image": MADE })))
        .unwrap();
    assert_eq!(info["made_of"]["base"], BASE);
    assert_eq!(info["made_of"]["notes"], json!(["no clipboard"]));
    let own = cli
        .call("images.info", Some(json!({ "image": BASE })))
        .unwrap();
    assert!(own.get("made_of").is_none());
    let base = json!({ "image": BASE });
    let in_use = ("conflict".to_string(), MADE.to_string());
    assert_eq!(refused(&cli, "images.delete", base.clone()), in_use);
    cli.call("images.delete", Some(json!({ "image": MADE })))
        .unwrap();
    cli.call("images.delete", Some(base)).unwrap();
}

#[test]
fn an_image_without_the_agent_gives_no_copies() {
    let setup = service_with("system-copies", |root, _| {
        made(root, MADE, &json!([]));
        made(root, "with-agent", &json!(["agent"]));
    });
    let cli = client(&setup, "luzctl/0.1.0");
    let create = |image: &str| {
        let mut config = config();
        config["image"]["id"] = json!(image);
        cli.call(
            "devices.create",
            Some(json!({ "name": image, "config": config })),
        )
    };
    create(MADE).unwrap();
    create("with-agent").unwrap();
    let no_agent = ("not_supported".to_string(), "no_agent".to_string());
    let prepare = json!({ "image": MADE });
    assert_eq!(refused(&cli, "images.prepare", prepare), no_agent);
    let clone = |device: &str| json!({ "device": device, "name": format!("{device} 2") });
    assert_eq!(refused(&cli, "devices.clone", clone(MADE)), no_agent);
    cli.call("devices.clone", Some(clone("with-agent")))
        .unwrap();
    // The device itself starts as any other.
    cli.call("devices.start", Some(json!({ "device": MADE })))
        .unwrap();
    state_event(&cli, "running");
    cli.call("devices.kill", Some(json!({ "device": MADE })))
        .unwrap();
}
