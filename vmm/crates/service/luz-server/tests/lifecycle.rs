// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service end to end over its real endpoint, with a runtime without VMs (`support`): a device's life,
//! two clients seeing each other's devices and events, unique names and ADB ports, ownership, retries.
#![cfg(windows)]

mod common;

use std::time::Duration;

use common::{WAIT, client, config, kind, service, state_event};
use luz_api_client::Client;
use serde_json::{Value, json};

#[test]
fn a_device_s_life_seen_by_two_clients() {
    let setup = service("life");
    let cli = client(&setup, "luzctl/0.1.0");
    let manager = client(&setup, "luzarix-manager/0.2.0");
    assert_eq!(cli.hello["client"], "luzctl");

    let phone = cli
        .call(
            "devices.create",
            Some(json!({ "name": "Phone 1", "config": config() })),
        )
        .unwrap();
    assert_eq!(phone["creator"], "luzctl");
    assert_eq!(phone["state"], "stopped");
    assert!(["aurora", "flow"].contains(&phone["config"]["wallpaper"].as_str().unwrap()));
    let added = manager
        .wait_for(WAIT, |event, _| event == "device.added")
        .unwrap();
    assert_eq!(added.1["id"], phone["id"]);

    let started = cli
        .call("devices.start", Some(json!({ "device": "phone 1" })))
        .unwrap();
    assert_eq!(started["started_by"], "luzctl");
    let progress = manager
        .wait_for(WAIT, |event, _| event == "device.boot_progress")
        .unwrap();
    assert_eq!(progress.1["stage"], "zygote");
    assert_eq!(state_event(&manager, "running")["boot_ms"], 200);
    let clip =
        json!({ "device": "Phone 1", "method": "agent.clipboard.set", "params": { "text": "hi" } });
    assert_eq!(cli.call("device.call", Some(clip)).unwrap(), json!({}));
    let endpoint = cli
        .call("device.endpoint", Some(json!({ "device": "Phone 1" })))
        .unwrap();
    assert_eq!(endpoint["lvmp_versions"], json!(["1.4"]));

    assert_eq!(
        kind(manager.call("devices.stop", Some(json!({ "device": "Phone 1" })))),
        "force_required"
    );
    let stopped = manager
        .call(
            "devices.stop",
            Some(json!({ "device": "Phone 1", "force": true })),
        )
        .unwrap();
    assert_eq!(stopped["state"], "stopped");
    assert_eq!(state_event(&cli, "stopped")["by"], "luzarix-manager");

    cli.call("devices.delete", Some(json!({ "device": "Phone 1" })))
        .unwrap();
    let removed = manager
        .wait_for(WAIT, |event, _| event == "device.removed")
        .unwrap();
    assert_eq!(removed.1, json!({ "device": phone["id"], "by": "luzctl" }));
    let list = manager.call("devices.list", None).unwrap();
    assert_eq!(list["devices"], json!([]));
}

#[test]
fn names_ports_and_rules() {
    let setup = service("rules");
    let cli = client(&setup, "luzctl/0.1.0");
    let first = cli
        .call(
            "devices.create",
            Some(json!({ "name": "Phone 1", "config": config() })),
        )
        .unwrap();
    let taken = cli.call(
        "devices.create",
        Some(json!({ "name": "PHONE 1", "config": config() })),
    );
    assert_eq!(kind(taken), "conflict");
    let second = cli
        .call(
            "devices.create",
            Some(json!({ "name": "Phone 2", "config": config() })),
        )
        .unwrap();
    assert_ne!(first["adb_port"], second["adb_port"]);
    let renamed = cli
        .call(
            "devices.update",
            Some(json!({ "device": "Phone 2", "name": "Tablet" })),
        )
        .unwrap();
    assert_eq!(renamed["name"], "Tablet");
    let info = cli.call("service.info", None).unwrap();
    assert_eq!(info["devices"], json!({ "total": 2, "running": 0 }));
    assert_eq!(info["runtime"], "fake");
}

#[test]
fn refusals() {
    let setup = service("refusals");
    let cli = client(&setup, "luzctl/0.1.0");
    cli.call(
        "devices.create",
        Some(json!({ "name": "Phone 1", "config": config() })),
    )
    .unwrap();
    let proxy = json!({ "mode": "wifi", "proxy": "socks5://127.0.0.1:1080" });
    for (member, value, refused) in [
        ("network", proxy, "not_supported"),
        ("image", json!({ "id": "android-99" }), "not_found"),
        // Android would take it for GMT.
        ("time_zone", json!("Europe/Nowhere"), "invalid_params"),
    ] {
        let mut config = config();
        config[member] = value;
        let params = json!({ "name": "Phone 3", "config": config });
        assert_eq!(kind(cli.call("devices.create", Some(params))), refused);
    }
    assert_eq!(
        kind(cli.call("devices.get", Some(json!({ "device": "nobody" })))),
        "not_found"
    );
    assert_eq!(
        kind(cli.call("images.import", Some(json!({ "path": "C:/no/such/image" })))),
        "invalid_params"
    );
    let images = cli.call("images.list", None).unwrap();
    assert_eq!(images["images"][0]["devices"], 1);
    assert_eq!(
        kind(cli.call(
            "images.delete",
            Some(json!({ "image": "android-17-x86_64-luz" }))
        )),
        "conflict"
    );
}

#[test]
fn a_retry_with_the_same_request_id_runs_once() {
    let setup = service("retry");
    let cli = client(&setup, "luzctl/0.1.0");
    let params = json!({ "name": "Phone 1", "config": config() });
    let first = cli
        .call_once("devices.create", Some(params.clone()), "create-1")
        .unwrap();
    let again = cli
        .call_once("devices.create", Some(params), "create-1")
        .unwrap();
    assert_eq!(first["id"], again["id"]);
    let list = cli.call("devices.list", None).unwrap();
    assert_eq!(list["devices"].as_array().unwrap().len(), 1);
}

#[test]
fn the_session_starts_with_hello() {
    let setup = service("hello");
    let old = Client::connect_to(&setup.endpoint, "luzctl/0.1.0", &[], WAIT);
    assert!(old.is_ok());
    let stream = luz_platform::pipe::PipeStream::connect(&setup.endpoint, WAIT).unwrap();
    let (reader, mut writer) = stream.split().unwrap();
    use std::io::{BufRead, BufReader, Write};
    writer
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"devices.list\"}\n")
        .unwrap();
    let mut line = String::new();
    BufReader::new(reader).read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer["error"]["data"]["kind"], "invalid_request");
}

#[test]
fn lvmp_events_of_a_subscribed_device() {
    let setup = service("events");
    let cli = client(&setup, "luzctl/0.1.0");
    let quiet = client(&setup, "other/1");
    cli.call(
        "devices.create",
        Some(json!({ "name": "Phone 1", "config": config() })),
    )
    .unwrap();
    let subscribe = json!({ "device": "Phone 1", "events": ["vm.boot_completed"] });
    assert_eq!(
        cli.call("device.subscribe", Some(subscribe)).unwrap(),
        json!({})
    );
    cli.call("devices.start", Some(json!({ "device": "Phone 1" })))
        .unwrap();
    let event = cli
        .wait_for(WAIT, |event, _| event == "device.event")
        .expect("device.event");
    assert_eq!(event.1["event"], "vm.boot_completed");
    assert_eq!(event.1["params"]["boot_ms"], 200);
    let killed = cli
        .call("devices.kill", Some(json!({ "device": "Phone 1" })))
        .unwrap();
    assert_eq!(killed["state"], "stopped");
    // A connection that did not subscribe hears none of the device's LVMP events.
    assert!(
        quiet
            .wait_for(Duration::from_millis(300), |event, _| event
                == "device.event")
            .is_none()
    );
}

#[test]
fn root_goes_off_only_where_the_image_can_close_it() {
    let setup = service("root");
    let cli = client(&setup, "luzctl/0.1.0");
    let create = |name: &str, root: Option<bool>| {
        let mut config = config();
        config["luz_config"] = json!("1.4");
        if let Some(root) = root {
            config["root"] = json!(root);
        }
        cli.call(
            "devices.create",
            Some(json!({ "name": name, "config": config })),
        )
    };
    create("Plain", None).unwrap();
    create("Open", Some(true)).unwrap();
    assert_eq!(kind(create("Closed", Some(false))), "not_supported");
    let pack = setup.root.join("images/android-17-x86_64-luz/pack.json");
    let text = std::fs::read_to_string(&pack).unwrap();
    let able = text.replace(
        r#""variant":"luz""#,
        r#""variant":"luz","features":["root_switch"]"#,
    );
    std::fs::write(&pack, able).unwrap();
    let closed = create("Closed", Some(false)).unwrap();
    assert_eq!(closed["config"]["root"], false);
}

#[test]
fn a_device_gets_only_the_apps_its_image_offers() {
    let setup = service("apps");
    let cli = client(&setup, "luzctl/0.1.0");
    let pack = setup.root.join("images/android-17-x86_64-luz/pack.json");
    let text = std::fs::read_to_string(&pack).unwrap();
    let offers = r#""variant":"luz","features":["app_clock"]"#;
    std::fs::write(&pack, text.replace(r#""variant":"luz""#, offers)).unwrap();
    let create = |name: &str, apps: &[&str]| {
        let config = json!({ "luz_config": "1.4", "profile": "testing",
            "image": { "id": "android-17-x86_64-luz" }, "apps": apps });
        cli.call(
            "devices.create",
            Some(json!({ "name": name, "config": config })),
        )
    };
    let made = create("With a clock", &["clock"]).unwrap();
    assert_eq!(made["config"]["apps"], json!(["clock"]));
    let refused = create("With a game", &["clock", "game"]);
    assert_eq!(kind(refused), "not_supported");
}

#[test]
fn profiles_give_their_values_in_the_configuration_s_words() {
    let setup = service("profiles");
    let cli = client(&setup, "luzctl/0.1.0");
    let list = cli.call("profiles.list", None).unwrap();
    let profiles = list["profiles"].as_array().unwrap();
    let ids: Vec<_> = profiles.iter().map(|profile| &profile["id"]).collect();
    assert_eq!(ids, ["minimal", "automation", "testing", "performance"]);
    assert_eq!(profiles[0]["cpu_limit"], 2);
    // The values are members of a configuration as they are.
    for profile in profiles {
        let mut config = profile["defaults"].clone();
        config["luz_config"] = json!("1.4");
        config["profile"] = profile["id"].clone();
        config["image"] = json!({ "id": "android-17-x86_64-luz" });
        let name = profile["id"].as_str().unwrap();
        let made = cli.call(
            "devices.create",
            Some(json!({ "name": name, "config": config })),
        );
        assert_eq!(made.unwrap()["config"]["cpu"], profile["defaults"]["cpu"]);
    }
}
