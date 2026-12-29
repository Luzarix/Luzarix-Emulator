// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a token may do with a device that sleeps (ADR 0040, ADR 0044).

use serde_json::json;

use crate::common::{client, state_event};
use crate::net;
use crate::rights::{create, device, kind, sign_in};

#[test]
fn control_wakes_a_sleeping_device_and_drops_nothing() {
    let net = net("asleep", "");
    let near = client(&net.setup, "near/1.0");
    let id = create(&near, "Phone");
    near.call("devices.start", device(&id)).unwrap();
    state_event(&near, "running");
    let asleep = near.call("devices.suspend", device(&id)).unwrap();
    assert_eq!(asleep["suspended"], true);
    let (mut far, _) = sign_in(&net, "control", &[]);
    let cold = Some(json!({ "device": id, "cold": true }));
    let refused = far.call("devices.start", cold.clone());
    assert_eq!(kind(&refused), "not_permitted", "what was open would go");
    far.call("devices.start", device(&id)).unwrap();
    state_event(&near, "running");
    // Its own to put to sleep, and then its own to start anew.
    far.call("devices.suspend", device(&id)).unwrap();
    far.call("devices.start", cold).unwrap();
    state_event(&near, "running");
    near.call("devices.kill", Some(json!({ "device": id, "force": true })))
        .unwrap();
}
