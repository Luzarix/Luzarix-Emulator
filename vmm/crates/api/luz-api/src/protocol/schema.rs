// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! JSON Schema of `lea/1`, generated from the types and checked in as `docs/api.schema.json`.
//!
//! Besides the message schema it carries two tables for validators and clients:
//! `x-lea-methods` (method → params and result schemas) and `x-lea-events` (event → payload schema).

use luz_control::protocol::CatalogEntry;
use schemars::SchemaGenerator;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

use super::API_VERSION;
use super::calls::METHODS;
use super::envelope::Message;
use super::events::EVENTS;

/// Schema of every `lea/1` message, with the method and event tables.
pub fn api_schema() -> Value {
    let mut generator = SchemaSettings::draft2020_12().into_generator();
    let methods = catalog_table(&mut generator, METHODS);
    let events = catalog_table(&mut generator, EVENTS);
    let mut root = generator.root_schema_for::<Message>().to_value();
    if let Some(object) = root.as_object_mut() {
        object.insert(
            "$id".into(),
            json!(format!("urn:luzarix:lea:{API_VERSION}")),
        );
        object.insert(
            "title".into(),
            json!(format!("lea/1 {API_VERSION} message")),
        );
        object.insert("x-lea-version".into(), json!(API_VERSION));
        object.insert("x-lea-methods".into(), methods);
        object.insert("x-lea-events".into(), events);
    }
    root
}

/// The schema as checked in: pretty JSON with a final newline.
pub fn api_schema_text() -> String {
    let mut text = serde_json::to_string_pretty(&api_schema()).unwrap_or_default();
    text.push('\n');
    text
}

fn catalog_table(generator: &mut SchemaGenerator, table: &[CatalogEntry]) -> Value {
    let mut rows = Map::new();
    for entry in table {
        let params = entry.params.map(|schema| schema(generator).to_value());
        let result = entry.result.map(|schema| schema(generator).to_value());
        rows.insert(
            entry.name.into(),
            json!({ "params": params, "result": result }),
        );
    }
    Value::Object(rows)
}
