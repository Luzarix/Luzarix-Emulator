// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `docs/api.schema.json` is generated from the types and must stay in sync with them.
//!
//! Regenerate: set `LUZ_WRITE_SCHEMAS=1` and run `cargo test -p luz-api --test schema`.

use std::collections::HashSet;
use std::path::PathBuf;

use luz_api::protocol::{EVENTS, METHODS, api_schema_text};

fn schema_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../docs/api.schema.json")
}

#[test]
fn checked_in_schema_matches_the_types() {
    let generated = api_schema_text();
    let path = schema_path();
    if std::env::var_os("LUZ_WRITE_SCHEMAS").is_some() {
        std::fs::write(&path, &generated).expect("write docs/api.schema.json");
    }
    let checked_in = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        checked_in == generated,
        "docs/api.schema.json is out of date: run `LUZ_WRITE_SCHEMAS=1 cargo test -p luz-api --test schema`"
    );
}

#[test]
fn wire_names_are_unique_and_well_formed() {
    let mut seen = HashSet::new();
    for entry in METHODS.iter().chain(EVENTS) {
        assert!(
            seen.insert(entry.name),
            "duplicate wire name {}",
            entry.name
        );
        let well_formed = entry.name.split('.').all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        });
        assert!(
            well_formed,
            "wire name {} is not dotted snake_case",
            entry.name
        );
    }
}

#[test]
fn every_method_has_a_result_and_no_event_has_one() {
    assert!(METHODS.iter().all(|entry| entry.result.is_some()));
    assert!(
        EVENTS
            .iter()
            .all(|entry| entry.result.is_none() && entry.params.is_some())
    );
}

#[test]
fn groups_are_the_documented_ones() {
    let methods = [
        "session.",
        "service.",
        "host.",
        "images.",
        "layers.",
        "devices.",
        "snapshots.",
        "device.",
        "stream.",
        "catalog.",
        "runtime.",
        "pull.",
        "network.",
        "profiles.",
        "proxies.",
        "access.",
    ];
    assert!(
        METHODS
            .iter()
            .all(|entry| methods.iter().any(|group| entry.name.starts_with(group)))
    );
    assert!(EVENTS.iter().all(|entry| {
        ["device.", "image.", "layer.", "stream.", "pull.", "proxy."]
            .iter()
            .any(|group| entry.name.starts_with(group))
    }));
}
