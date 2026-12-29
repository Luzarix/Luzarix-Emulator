// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Devices that name a proxy: how they start, how they do not, and what happens while they run. `fake-proxy` in a device's
//! folder is what the fake runtime was told to go through.

use std::fs;

use luz_api_client::Client;
use luz_runner::fake::{PROXY_FILE, PROXY_REFUSED_FILE};
use serde_json::{Value, json};

use crate::common::{Setup, client, config, service, service_with};
use crate::{add, device, proxied, proxies, refusal, with_proxy};

const NOBODY: &str = "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35";
const MEMBER: &str = "config.network.proxy_id";

/// What the device goes through.
fn through(setup: &Setup, device: &str) -> String {
    let file = setup
        .root
        .join("data/devices")
        .join(device)
        .join(PROXY_FILE);
    fs::read_to_string(file).unwrap_or_default()
}

fn act(client: &Client, verb: &str, device: &str) -> Result<Value, luz_api_client::RpcError> {
    client.call(
        &format!("devices.{verb}"),
        Some(json!({ "device": device })),
    )
}

/// Starts the device and waits until its runtime answers.
fn start(client: &Client, device: &str) {
    act(client, "start", device).unwrap();
    crate::common::state_event(client, "running");
}

#[test]
fn a_device_starts_with_the_address_of_now() {
    let setup = proxied("proxy-start");
    let client = client(&setup, "test/1.0");
    let id = add(&client, "socks5://jo:p%40ss@192.0.2.1:1080");
    let one = device(&client, "One", &id);
    start(&client, &one);
    assert_eq!(through(&setup, &one), "socks5://jo:p%40ss@192.0.2.1:1080");
    act(&client, "kill", &one).unwrap();
    let change = json!({ "proxy": id, "url": "http://jo@192.0.2.1:80" });
    client.call("proxies.update", Some(change)).unwrap();
    start(&client, &one);
    assert_eq!(through(&setup, &one), "http://jo:p%40ss@192.0.2.1:80");
    // The password is nowhere in the device's files but in the fake's own.
    for entry in fs::read_dir(setup.root.join("data/devices").join(&one)).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read(&path).unwrap_or_default();
        let found = text.windows(6).any(|part| part == b"p%40ss");
        assert!(!found || path.ends_with(PROXY_FILE), "{}", path.display());
    }
}

#[test]
fn no_way_leads_to_a_direct_connection() {
    let setup = proxied("proxy-never-direct");
    let client = client(&setup, "test/1.0");
    let id = add(&client, "http://192.0.2.1:80");
    let create = |network: Value| {
        let params = json!({ "name": "Refused", "config": with_proxy(&network) });
        refusal(client.call("devices.create", Some(params)))
    };
    let unknown = create(json!({ "mode": "wifi", "proxy_id": NOBODY }));
    assert_eq!(unknown, ("not_found".into(), MEMBER.into()));
    let both =
        create(json!({ "mode": "mobile", "country": "DE", "proxy_id": id, "proxy": "http://h:1" }));
    assert_eq!(both, ("invalid_params".into(), MEMBER.into()));
    // The proxy went without the service: the file was replaced, or the device came from elsewhere.
    let one = device(&client, "One", &id);
    let mut record = setup.service.resolve(&one).unwrap();
    record.config =
        serde_json::from_value(with_proxy(&json!({ "mode": "wifi", "proxy_id": NOBODY }))).unwrap();
    setup.service.put(record).unwrap();
    assert_eq!(
        refusal(act(&client, "start", &one)),
        ("not_found".into(), MEMBER.into())
    );
    assert_eq!(through(&setup, &one), "", "it never started");
}

#[test]
fn a_pack_without_a_network_stack_has_no_proxies() {
    let setup = service("proxy-old-pack");
    let client = client(&setup, "test/1.0");
    let id = add(&client, "http://192.0.2.1:80");
    let config = with_proxy(&json!({ "mode": "wifi", "proxy_id": id }));
    let refused = client.call(
        "devices.create",
        Some(json!({ "name": "One", "config": config })),
    );
    assert_eq!(
        refusal(refused),
        ("not_supported".into(), "network.proxy_id".into())
    );
}

/// The list of another user or computer: `prepare` writes it before the service starts.
fn foreign(tag: &str, text: &'static str) -> Setup {
    service_with(tag, |root, _| {
        fs::write(root.join("luz-net.exe"), b"").unwrap();
        fs::create_dir_all(root.join("data/proxies")).unwrap();
        fs::write(root.join("data/proxies/proxies.json"), text).unwrap();
    })
}

#[test]
fn a_password_that_does_not_open_stops_the_start() {
    let setup = foreign(
        "proxy-foreign",
        r#"{"format":1,"proxies":[{"id":"6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35","kind":"http","host":"192.0.2.1",
            "port":80,"username":"jo","password":"0102"}]}"#,
    );
    let client = client(&setup, "test/1.0");
    let listed = &proxies(&client)[0];
    assert!(
        listed["problem"]
            .as_str()
            .unwrap()
            .contains("another computer")
    );
    let one = device(&client, "One", NOBODY);
    assert_eq!(
        refusal(act(&client, "start", &one)),
        ("resource".into(), MEMBER.into())
    );
    let check = client.call("proxies.check", Some(json!({ "proxy": NOBODY })));
    assert_eq!(refusal(check).0, "resource");
    let again = json!({ "proxy": NOBODY, "url": "http://jo:again@192.0.2.1:80" });
    let changed = client.call("proxies.update", Some(again)).unwrap();
    assert!(changed.get("problem").is_none());
    start(&client, &one);
    assert_eq!(through(&setup, &one), "http://jo:again@192.0.2.1:80");
}

#[test]
fn a_damaged_list_stops_the_start_and_stays_as_it_is() {
    let text = r#"{"format":1,"proxies":[{"id":"#;
    let setup = foreign("proxy-damaged", text);
    let client = client(&setup, "test/1.0");
    let (kind, detail) = refusal(client.call("proxies.list", None));
    assert!(
        kind == "resource" && detail.contains("proxies.json"),
        "{detail}"
    );
    let add = client.call("proxies.add", Some(json!({ "url": "http://192.0.2.1:80" })));
    assert_eq!(refusal(add).0, "resource");
    let made = client.call(
        "devices.create",
        Some(json!({ "name": "One", "config": config() })),
    );
    let one = made.unwrap()["id"].as_str().unwrap().to_string();
    let mut record = setup.service.resolve(&one).unwrap();
    record.config =
        serde_json::from_value(with_proxy(&json!({ "mode": "wifi", "proxy_id": NOBODY }))).unwrap();
    setup.service.put(record).unwrap();
    assert_eq!(
        refusal(act(&client, "start", &one)),
        ("resource".into(), MEMBER.into())
    );
    let kept = fs::read_to_string(setup.root.join("data/proxies/proxies.json")).unwrap();
    assert_eq!(kept, text);
}

#[test]
fn a_changed_proxy_reaches_the_running_devices_or_nothing_is_kept() {
    let setup = proxied("proxy-running");
    let client = client(&setup, "test/1.0");
    let id = add(&client, "http://jo:pw@192.0.2.1:80");
    let (one, two) = (device(&client, "One", &id), device(&client, "Two", &id));
    start(&client, &one);
    start(&client, &two);
    let update = |port: u16| {
        let url = format!("http://jo@192.0.2.1:{port}");
        client.call("proxies.update", Some(json!({ "proxy": id, "url": url })))
    };
    update(81).unwrap();
    for device in [&one, &two] {
        let told: Value = serde_json::from_str(&through(&setup, device)).unwrap();
        let expected = json!({ "kind": "http", "host": "192.0.2.1", "port": 81, "username": "jo", "password": "pw" });
        assert_eq!(told, expected);
    }
    // Only the name: no device hears of it, although one would refuse.
    let refuses = setup
        .root
        .join("data/devices")
        .join(&two)
        .join(PROXY_REFUSED_FILE);
    fs::write(&refuses, b"").unwrap();
    client
        .call("proxies.update", Some(json!({ "proxy": id, "name": "N" })))
        .unwrap();
    assert_eq!(refusal(update(82)), ("not_supported".into(), two.clone()));
    assert_eq!(proxies(&client)[0]["port"], 81);
    let told: Value = serde_json::from_str(&through(&setup, &one)).unwrap();
    assert_eq!(told["port"], 81, "the first one goes back");
}

#[test]
fn the_proxy_alone_can_be_changed_while_a_device_runs() {
    let setup = proxied("proxy-switch");
    let client = client(&setup, "test/1.0");
    let id = add(&client, "socks5://192.0.2.1:1080");
    let made = client.call(
        "devices.create",
        Some(json!({ "name": "One", "config": config() })),
    );
    let made = made.unwrap();
    let one = made["id"].as_str().unwrap();
    start(&client, one);
    assert_eq!(through(&setup, one), "direct");
    let update = |network: Value, more: &[(&str, Value)]| {
        let mut config = made["config"].clone();
        config["luz_config"] = json!("1.4");
        config["network"] = network;
        for (name, value) in more {
            config[name] = value.clone();
        }
        client.call(
            "devices.update",
            Some(json!({ "device": one, "config": config })),
        )
    };
    let listed = json!({ "mode": "wifi", "proxy_id": id });
    let updated = update(listed.clone(), &[]).unwrap();
    assert_eq!(updated["config"]["network"], listed);
    assert!(through(&setup, one).contains("192.0.2.1"));
    assert_eq!(
        refusal(update(listed.clone(), &[("root", json!(false))])).0,
        "vm_state"
    );
    assert_eq!(
        refusal(update(json!({ "mode": "none" }), &[])).0,
        "vm_state"
    );
    let wrong = update(json!({ "mode": "wifi", "proxy": "http://192.0.2.1" }), &[]);
    assert_eq!(
        refusal(wrong),
        ("invalid_params".into(), "config.network.proxy".into())
    );
    // A person who takes the proxy away asked for the direct connection.
    let refuses = setup
        .root
        .join("data/devices")
        .join(one)
        .join(PROXY_REFUSED_FILE);
    fs::write(&refuses, b"").unwrap();
    assert_eq!(
        refusal(update(json!({ "mode": "wifi" }), &[])).0,
        "not_supported"
    );
    let kept = client
        .call("devices.get", Some(json!({ "device": one })))
        .unwrap();
    assert_eq!(kept["config"]["network"], listed, "nothing kept");
    fs::remove_file(&refuses).unwrap();
    update(json!({ "mode": "wifi" }), &[]).unwrap();
    assert_eq!(through(&setup, one), "null");
}
