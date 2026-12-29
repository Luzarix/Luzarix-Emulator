// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Adding, importing, changing and deleting.

use std::fs;

use serde_json::json;

use crate::common::{WAIT, client, state_event};
use crate::{add, device, heard, listener, proxied, proxies, refusal};

const LINK: &str = "https://provider.example/rotate?key=k3y";

#[test]
fn a_proxy_is_added_changed_and_deleted_without_showing_its_secrets() {
    let setup = proxied("proxy-list");
    let client = listener(&setup);
    let given = json!({ "url": "socks5://jo:hunter2@Gate.Example:1080", "name": "Home", "rotate_url": LINK });
    let added = client.call("proxies.add", Some(given)).unwrap();
    assert!(heard(&client));
    let id = added["id"].clone();
    let expected = json!({ "id": id, "name": "Home", "kind": "socks5", "host": "gate.example", "port": 1080,
        "username": "jo", "has_password": true, "can_rotate": true, "devices": [] });
    assert_eq!(added, expected);
    assert_eq!(proxies(&client), [added]);
    let kept = fs::read_to_string(setup.root.join("data/proxies/proxies.json")).unwrap();
    assert!(!kept.contains("hunter2") && !kept.contains("k3y"));

    let update = |change| client.call("proxies.update", Some(change));
    let changed = update(json!({ "proxy": id, "name": "", "rotate_url": "" })).unwrap();
    assert!(changed.get("name").is_none() && changed["can_rotate"] == false);
    let changed = update(json!({ "proxy": id, "url": "socks5://jo@gate.example:1081" })).unwrap();
    assert!(changed["port"] == 1081 && changed["has_password"] == true);
    let changed = update(json!({ "proxy": id, "url": "socks5://gate.example:1081" })).unwrap();
    assert!(changed["has_password"] == false && changed.get("username").is_none());

    client
        .call("proxies.delete", Some(json!({ "proxy": id })))
        .unwrap();
    assert!(proxies(&client).is_empty());
    for method in [
        "proxies.update",
        "proxies.delete",
        "proxies.check",
        "proxies.rotate",
    ] {
        let refused = refusal(client.call(method, Some(json!({ "proxy": id }))));
        assert_eq!(refused.0, "not_found", "{method}");
    }
}

#[test]
fn what_is_no_proxy_is_refused_by_its_member() {
    let setup = proxied("proxy-refused");
    let client = client(&setup, "test/1.0");
    let ok = "http://192.0.2.1:80";
    for (params, detail) in [
        (json!({ "url": "https://192.0.2.1:80" }), "url"),
        (json!({ "url": "http://[2001:db8::1]:80" }), "url"),
        (json!({ "url": ok, "name": " x" }), "name"),
        (json!({ "url": ok, "rotate_url": "ftp://x" }), "rotate_url"),
    ] {
        let refused = refusal(client.call("proxies.add", Some(params)));
        assert_eq!(refused, ("invalid_params".into(), detail.into()));
    }
    let id = add(&client, ok);
    let again = refusal(client.call("proxies.add", Some(json!({ "url": ok }))));
    assert_eq!(again, ("conflict".into(), id));
}

#[test]
fn an_import_tells_about_each_line_by_number() {
    let setup = proxied("proxy-import");
    let client = listener(&setup);
    let listed = add(&client, "http://jo:old@192.0.2.1:80");
    assert!(heard(&client));
    let text = "# mine\n192.0.2.1:80:jo:old\n\n192.0.2.2:1080:jo:hunter2\nhunter2\nsocks4://192.0.2.3:9\nhttp://jo:old@192.0.2.1:80";
    let import = |text: &str| {
        let params = json!({ "text": text, "kind": "http" });
        client.call("proxies.import", Some(params)).unwrap()
    };
    let done = import(text);
    assert!(heard(&client) && !done.to_string().contains("hunter2"));
    let added = done["added"].as_array().unwrap();
    let hosts: Vec<_> = added
        .iter()
        .map(|p| (p["kind"].clone(), p["host"].clone()))
        .collect();
    assert_eq!(
        hosts,
        [
            (json!("http"), json!("192.0.2.2")),
            (json!("socks4"), json!("192.0.2.3"))
        ]
    );
    let skipped = done["skipped"].as_array().unwrap();
    let lines: Vec<_> = skipped
        .iter()
        .map(|s| (s["line"].clone(), s["listed"].clone()))
        .collect();
    assert_eq!(
        lines,
        [
            (json!(2), json!(listed)),
            (json!(5), json!(null)),
            (json!(7), json!(listed))
        ]
    );
    // Nothing new: nobody has to ask again.
    assert_eq!(import("192.0.2.2:1080:jo:hunter2")["added"], json!([]));
    let quiet = client.wait_for(std::time::Duration::from_millis(300), |event, _| {
        event == "proxy.changed"
    });
    assert!(quiet.is_none());
    let many = "192.0.2.9:1\n".repeat(10_001);
    let refused = refusal(client.call("proxies.import", Some(json!({ "text": many }))));
    assert_eq!(refused, ("invalid_params".into(), "text".into()));
}

/// Some providers keep the session, and so the exit address, in the password.
#[test]
fn an_import_leaves_out_only_the_same_password() {
    let setup = proxied("proxy-sessions");
    let client = client(&setup, "test/1.0");
    let lines = "192.0.2.1:80:jo:one\n192.0.2.1:80:jo:two\n192.0.2.1:80:jo:three";
    let import = || {
        let done = client.call("proxies.import", Some(json!({ "text": lines })));
        let done = done.unwrap();
        let count = |member: &str| done[member].as_array().unwrap().len();
        (count("added"), count("skipped"))
    };
    assert_eq!(import(), (3, 0));
    assert_eq!(import(), (0, 3));
    assert_eq!(proxies(&client).len(), 3);
}

#[test]
fn devices_keep_a_proxy_from_being_deleted_until_they_are_detached() {
    let setup = proxied("proxy-delete");
    let client = listener(&setup);
    let id = add(&client, "http://192.0.2.1:80");
    let one = device(&client, "One", &id);
    assert_eq!(proxies(&client)[0]["devices"], json!([one]));
    let delete = |params| client.call("proxies.delete", Some(params));
    assert_eq!(
        refusal(delete(json!({ "proxy": id }))),
        ("conflict".into(), one.clone())
    );

    client
        .call("devices.start", Some(json!({ "device": one })))
        .unwrap();
    let running = refusal(delete(json!({ "proxy": id, "detach": true })));
    assert_eq!(running, ("conflict".into(), one.clone()));
    client
        .call("devices.kill", Some(json!({ "device": one })))
        .unwrap();
    // Until it ended it is a running one.
    state_event(&client, "stopped");
    delete(json!({ "proxy": id, "detach": true })).unwrap();
    let updated = client
        .wait_for(WAIT, |event, _| event == "device.updated")
        .unwrap()
        .1;
    assert_eq!(updated["config"]["network"], json!({ "mode": "wifi" }));
    let kept = client
        .call("devices.get", Some(json!({ "device": one })))
        .unwrap();
    assert_eq!(kept["config"]["network"], json!({ "mode": "wifi" }));
    assert!(proxies(&client).is_empty());
}
