// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Types shared by several method groups: selectors, names, labels.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use luz_control::protocol::types::common::{Arch, Empty};

/// A device by its id (UUID) or by its name; an id is matched first.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct DeviceSelector(#[schemars(length(min = 1, max = 64))] pub String);

/// A device's name: unique among the user's devices (ignoring case), 1–64 characters, no control
/// characters, no space at either end.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct DeviceName(
    #[schemars(regex(
        pattern = r"^[^\s\x00-\x1f\x7f](?:[^\x00-\x1f\x7f]{0,62}[^\s\x00-\x1f\x7f])?$"
    ))]
    pub String,
);

/// An image by its id (newest installed version) or `id@version`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct ImageSelector(
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}(@[0-9A-Za-z._-]{1,32})?$"))] pub String,
);

/// Labels a client puts on a device to find its own (`luzarix.engine/workflow`); at most 32.
pub type Labels = BTreeMap<String, String>;

/// Params of the methods that only name a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceTarget {
    pub device: DeviceSelector,
}

/// Params of the methods that change or end a device: `force` is needed when another client created it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeviceAction {
    pub device: DeviceSelector,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
}

/// Params of the methods that only name an image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageTarget {
    pub image: ImageSelector,
}

/// Schema of a label map: key and value limits that serde does not check.
pub(crate) fn labels_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let mut schema = generator.subschema_for::<Labels>();
    if let Some(object) = schema.as_object_mut() {
        object.insert("maxProperties".into(), 32.into());
        object.insert(
            "propertyNames".into(),
            serde_json::json!({ "pattern": r"^[a-z0-9]([a-z0-9._/-]{0,62}[a-z0-9])?$" }),
        );
        object.insert(
            "additionalProperties".into(),
            serde_json::json!({ "type": "string", "maxLength": 256 }),
        );
    }
    schema
}
