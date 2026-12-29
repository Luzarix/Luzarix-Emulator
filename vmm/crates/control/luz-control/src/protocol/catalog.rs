// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The macro that turns a table of methods or events into a serde enum and a schema table.
//!
//! One table is the single source of the wire names, the Rust types and the JSON Schema; LVMP uses it here,
//! the service API (`luz-api`) through the export.

use schemars::{Schema, SchemaGenerator};

/// Generates the schema of one params, result or payload type.
pub type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

/// One row of a catalog: the wire name and the schemas of its params and result.
#[derive(Clone, Copy)]
pub struct CatalogEntry {
    pub name: &'static str,
    /// `None`: the method takes no `params` member.
    pub params: Option<SchemaFn>,
    /// `None` for events, which have no result.
    pub result: Option<SchemaFn>,
}

/// `wire_catalog! { enum Name, table TABLE { "wire.name" => Variant(Params) -> Result; ... } }`
///
/// The caller depends on `serde` and `schemars`.
#[macro_export]
macro_rules! wire_catalog {
    (
        $(#[$meta:meta])*
        enum $enum:ident, table $table:ident {
            $( $(#[$vmeta:meta])* $name:literal => $variant:ident $( ( $params:ty ) )? $( -> $result:ty )? ; )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(tag = "method", content = "params")]
        pub enum $enum {
            $( $(#[$vmeta])* #[serde(rename = $name)] $variant $( ($params) )?, )*
        }

        impl $enum {
            /// Wire name (`vm.pause`, `vm.state_changed`, ...).
            pub fn name(&self) -> &'static str {
                match self {
                    $( Self::$variant { .. } => $name, )*
                }
            }
        }

        /// Every entry with the schemas of its params and result, in table order.
        pub const $table: &[$crate::protocol::CatalogEntry] = &[
            $( $crate::protocol::CatalogEntry {
                name: $name,
                params: $crate::schema_fn!($($params)?),
                result: $crate::schema_fn!($($result)?),
            }, )*
        ];
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! schema_fn {
    () => {
        None
    };
    ($ty:ty) => {
        Some(|generator: &mut schemars::SchemaGenerator| generator.subschema_for::<$ty>())
    };
}
