// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! JSON Schema of LVMP, generated from the types and checked in as `docs/lvmp.schema.json`.
//!
//! Besides the message schema it carries two tables for validators and clients:
//! `x-lvmp-methods` (method → params and result schemas) and `x-lvmp-events` (event → payload schema).

use schemars::SchemaGenerator;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

use super::LVMP_VERSION;
use super::calls::METHODS;
use super::catalog::CatalogEntry;
use super::envelope::Message;
use super::events::EVENTS;

/// Schema of every LVMP message, with the method and event tables.
pub fn lvmp_schema() -> Value {
    let mut generator = SchemaSettings::draft2020_12().into_generator();
    let methods = catalog_table(&mut generator, METHODS);
    let events = catalog_table(&mut generator, EVENTS);
    let mut root = generator.root_schema_for::<Message>().to_value();
    if let Some(object) = root.as_object_mut() {
        object.insert(
            "$id".into(),
            json!(format!("urn:luzarix:lvmp:{LVMP_VERSION}")),
        );
        object.insert(
            "title".into(),
            json!(format!("LVMP {LVMP_VERSION} message")),
        );
        object.insert("x-lvmp-version".into(), json!(LVMP_VERSION));
        object.insert("x-lvmp-methods".into(), methods);
        object.insert("x-lvmp-events".into(), events);
    }
    root
}

/// The schema as checked in: pretty JSON with a final newline.
pub fn lvmp_schema_text() -> String {
    let mut text = serde_json::to_string_pretty(&lvmp_schema()).unwrap_or_default();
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
