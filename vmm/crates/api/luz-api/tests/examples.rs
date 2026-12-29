// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The exchanges in `docs/examples/api-*.json` decode into the types: every message, every result into its
//! method's result type, every client request answered once, and nothing is lost in a round trip.

use std::collections::HashMap;
use std::path::PathBuf;

use luz_api::protocol::{Id, Message, Outcome};
use luz_api::types::access::{AccessList, NetworkAccess, TokenAdded};
use luz_api::types::catalog::{Catalog, RuntimeInfo, RuntimeList};
use luz_api::types::common::Empty;
use luz_api::types::device::EndpointInfo;
use luz_api::types::devices::{DeviceInfo, DeviceList};
use luz_api::types::diagnose::Diagnosis;
use luz_api::types::host::HostCheck;
use luz_api::types::images::{ImageInfo, ImageList};
use luz_api::types::layers::{LayerInfo, LayerList};
use luz_api::types::network::OperatorList;
use luz_api::types::profiles::ProfileList;
use luz_api::types::proxies::{ImportedProxies, ProxyCheck, ProxyInfo, ProxyList};
use luz_api::types::recipes::RecipeReport;
use luz_api::types::session::{HelloResult, ServiceInfo};
use luz_api::types::snapshots::{SnapshotInfo, SnapshotList};
use serde::de::DeserializeOwned;
use serde_json::Value;

fn examples() -> Vec<(String, Vec<Value>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../docs/examples");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("docs/examples") {
        let path = entry.expect("entry").path();
        let name = path
            .file_name()
            .expect("name")
            .to_string_lossy()
            .to_string();
        if name.starts_with("api-") && name.ends_with(".json") {
            let text = std::fs::read_to_string(&path).expect("readable example");
            found.push((
                name,
                serde_json::from_str(&text).expect("example is a JSON array"),
            ));
        }
    }
    found
}

fn typed<T: DeserializeOwned>(value: &Value) -> Result<(), String> {
    serde_json::from_value::<T>(value.clone())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn check_result(method: &str, result: &Value) -> Result<(), String> {
    match method {
        "session.hello" => typed::<HelloResult>(result),
        "service.info" => typed::<ServiceInfo>(result),
        "host.check" => typed::<HostCheck>(result),
        "images.list" => typed::<ImageList>(result),
        "images.info" | "images.import" | "images.pull" | "images.prepare" => {
            typed::<ImageInfo>(result)
        }
        "catalog.list" => typed::<Catalog>(result),
        "runtime.list" => typed::<RuntimeList>(result),
        "runtime.pull" => typed::<RuntimeInfo>(result),
        "network.operators" => typed::<OperatorList>(result),
        "profiles.list" => typed::<ProfileList>(result),
        "layers.list" => typed::<LayerList>(result),
        "layers.add" | "layers.build" => typed::<LayerInfo>(result),
        "layers.check" => typed::<RecipeReport>(result),
        "devices.list" => typed::<DeviceList>(result),
        "devices.get" | "devices.create" | "devices.update" | "devices.clone" | "devices.start"
        | "devices.stop" | "devices.kill" | "devices.suspend" | "snapshots.load" => {
            typed::<DeviceInfo>(result)
        }
        "snapshots.list" => typed::<SnapshotList>(result),
        "snapshots.save" => typed::<SnapshotInfo>(result),
        "devices.diagnose" => typed::<Diagnosis>(result),
        "device.endpoint" => typed::<EndpointInfo>(result),
        "access.list" => typed::<AccessList>(result),
        "access.add" => typed::<TokenAdded>(result),
        "access.set_network" => typed::<NetworkAccess>(result),
        "proxies.list" => typed::<ProxyList>(result),
        "proxies.add" | "proxies.update" => typed::<ProxyInfo>(result),
        "proxies.import" => typed::<ImportedProxies>(result),
        "proxies.check" | "proxies.rotate" => typed::<ProxyCheck>(result),
        "device.call" => Ok(()),
        _ => typed::<Empty>(result),
    }
}

fn id_key(id: &Id) -> String {
    serde_json::to_string(id).expect("id serialises")
}

#[test]
fn examples_exist() {
    assert!(
        examples().len() >= 2,
        "expected api examples in docs/examples"
    );
}

#[test]
fn every_message_decodes_and_round_trips() {
    for (name, entries) in examples() {
        for (index, entry) in entries.iter().enumerate() {
            let raw = &entry["message"];
            let message: Message = serde_json::from_value(raw.clone())
                .unwrap_or_else(|e| panic!("{name} #{index}: {e}"));
            let back = serde_json::to_value(&message).expect("serialises");
            assert_eq!(&back, raw, "{name} #{index}: round trip");
            let from = entry["from"].as_str().unwrap_or_default();
            let expected = matches!(message, Message::Request(_));
            assert_eq!(from == "client", expected, "{name} #{index}: direction");
        }
    }
}

#[test]
fn every_request_gets_one_typed_answer() {
    for (name, entries) in examples() {
        let mut pending: HashMap<String, String> = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            match serde_json::from_value::<Message>(entry["message"].clone()).expect("decodes") {
                Message::Request(request) => {
                    let method = request.call.name().to_string();
                    assert!(
                        pending.insert(id_key(&request.id), method).is_none(),
                        "{name} #{index}"
                    );
                }
                Message::Response(response) => {
                    let id = response
                        .id
                        .as_ref()
                        .map(id_key)
                        .expect("answered request has an id");
                    let method = pending
                        .remove(&id)
                        .unwrap_or_else(|| panic!("{name} #{index}: unknown id"));
                    if let Outcome::Result(result) = &response.outcome {
                        check_result(&method, result)
                            .unwrap_or_else(|e| panic!("{name} #{index} {method}: {e}"));
                    }
                }
                Message::Notification(_) => {}
            }
        }
        assert!(pending.is_empty(), "{name}: unanswered {pending:?}");
    }
}
