// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The list of proxies over the network (ADR 0049): only for `manage`, and without its secrets.

use serde_json::json;

use crate::common::client;
use crate::net;
use crate::rights::{device, kind, sign_in};

#[test]
fn the_list_of_proxies_needs_manage() {
    let net = net("proxies", "");
    let near = client(&net.setup, "near/1.0");
    let params = json!({ "url": "http://jo:pass-word@192.0.2.9:3128",
        "rotate_url": "https://provider.example/r?key=pass-word" });
    let added = near.call("proxies.add", Some(params)).unwrap();

    let (mut worker, hello) = sign_in(&net, "control", &[]);
    assert!(
        !hello["methods"].to_string().contains("proxies."),
        "{hello}"
    );
    let named = Some(json!({ "proxy": added["id"] }));
    for (method, params) in [
        ("proxies.list", None),
        ("proxies.check", named.clone()),
        ("proxies.delete", named),
    ] {
        let refused = worker.call(method, params);
        assert_eq!(kind(&refused), "not_permitted", "{method}");
    }

    let (mut manager, hello) = sign_in(&net, "manage", &[]);
    assert!(hello["methods"].to_string().contains("proxies."), "{hello}");
    let list = manager.call("proxies.list", None).unwrap();
    assert_eq!(list["proxies"][0]["id"], added["id"]);
    assert!(!list.to_string().contains("pass-word"), "{list}");

    // A device's configuration names the proxy to everybody who may see the device: by its id, which tells nothing.
    let mut config = crate::common::config();
    config["luz_config"] = json!("1.4");
    config["network"] = json!({ "mode": "wifi", "proxy_id": added["id"] });
    let params = json!({ "name": "Phone", "config": config });
    near.call("devices.create", Some(params)).unwrap();
    let seen = worker.call("devices.get", device(&json!("Phone"))).unwrap();
    assert_eq!(seen["config"]["network"]["proxy_id"], added["id"]);
    assert!(!seen.to_string().contains("192.0.2.9"), "{seen}");
}
