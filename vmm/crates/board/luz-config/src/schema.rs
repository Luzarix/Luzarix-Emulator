// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! JSON Schema of `luz-config`, generated from the types and checked in as `docs/config.schema.json`.

use schemars::generate::SchemaSettings;
use serde_json::{Value, json};

use crate::CONFIG_VERSION;
use crate::config::DeviceConfig;

/// Schema of a device configuration file.
pub fn config_schema() -> Value {
    let generator = SchemaSettings::draft2020_12().into_generator();
    let mut root = generator.into_root_schema_for::<DeviceConfig>().to_value();
    if let Some(object) = root.as_object_mut() {
        let id = format!("urn:luzarix:luz-config:{CONFIG_VERSION}");
        object.insert("$id".into(), json!(id));
        object.insert(
            "title".into(),
            json!(format!("luz-config {CONFIG_VERSION}")),
        );
    }
    root
}

/// The schema as checked in: pretty JSON with a final newline.
pub fn config_schema_text() -> String {
    let mut text = serde_json::to_string_pretty(&config_schema()).unwrap_or_default();
    text.push('\n');
    text
}
