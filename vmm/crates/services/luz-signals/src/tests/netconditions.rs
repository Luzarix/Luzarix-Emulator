// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use super::Scratch;
use crate::netconditions::{NetConditions, preset};

type Sent = Arc<Mutex<Vec<Map<String, Value>>>>;
type Rat = Arc<Mutex<Option<String>>>;

fn conditions(dir: &Scratch, mode: &str, rat: Option<&str>) -> (NetConditions, Sent, Rat) {
    std::fs::write(
        dir.0.join("network.json"),
        json!({"mode": mode}).to_string(),
    )
    .unwrap();
    let sent: Sent = Arc::default();
    let generation: Rat = Arc::new(Mutex::new(rat.map(str::to_string)));
    let (to_send, to_read) = (sent.clone(), generation.clone());
    let conditions = NetConditions::new(
        &dir.0,
        mode,
        None,
        Box::new(move |values| {
            to_send.lock().unwrap().push(values.clone());
            Ok(json!({"applied": true}))
        }),
        Box::new(move || to_read.lock().unwrap().clone()),
        Box::new(|_| {}),
    );
    (conditions, sent, generation)
}

fn last(sent: &Sent) -> Map<String, Value> {
    sent.lock().unwrap().last().cloned().unwrap()
}

fn values(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

#[test]
fn auto_follows_the_generation() {
    let dir = Scratch::create("nc-auto");
    let (mut c, sent, generation) = conditions(&dir, "mobile", Some("lte"));
    c.apply().unwrap();
    assert_eq!(last(&sent), preset("lte").unwrap());
    *generation.lock().unwrap() = Some("gsm".into());
    assert!(c.stale());
    c.apply().unwrap();
    assert_eq!(last(&sent), preset("edge").unwrap());
    assert_eq!(c.status().generation.as_deref(), Some("gsm"));
}

#[test]
fn wifi_auto_leaves_the_network_alone() {
    let dir = Scratch::create("nc-wifi");
    let (c, _, _) = conditions(&dir, "wifi", None);
    assert!(c.target().is_empty());
}

#[test]
fn presets_and_values_are_kept() {
    let dir = Scratch::create("nc-kept");
    let (mut c, sent, _) = conditions(&dir, "mobile", Some("lte"));
    assert_eq!(
        c.set(Some("umts"), None, Map::new()).unwrap().choice,
        "umts"
    );
    assert_eq!(last(&sent), preset("umts").unwrap());
    c.set(
        None,
        None,
        values(json!({"latency_ms": 250, "loss_pct": 3})),
    )
    .unwrap();
    assert_eq!(
        last(&sent),
        values(json!({"latency_ms": 250, "loss_pct": 3}))
    );
    let stored: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.0.join("network.json")).unwrap())
            .unwrap();
    let expected = json!({"mode": "mobile", "conditions": {"auto": false, "values": {"latency_ms": 250, "loss_pct": 3}}});
    assert_eq!(stored, expected);
    assert!(c.set(Some("auto"), None, Map::new()).unwrap().auto);
    assert_eq!(last(&sent), preset("lte").unwrap());
    let offline = c.set(Some("offline"), None, Map::new()).unwrap();
    assert_eq!(Value::Object(offline.applied), json!({"offline": true}));
    let status = serde_json::to_value(c.status()).unwrap();
    assert_eq!(status["choice"], "offline");
}

#[test]
fn bad_requests() {
    let dir = Scratch::create("nc-bad");
    let (mut c, _, _) = conditions(&dir, "mobile", Some("lte"));
    assert!(c.set(Some("6g"), None, Map::new()).is_err());
    assert!(c.set(None, None, values(json!({"latency": 10}))).is_err());
    assert!(c.set(None, None, Map::new()).is_err());
}
