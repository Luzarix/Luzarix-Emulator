// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Device configuration schema (`luz-config`), profiles and their defaults (`docs/config.md`).
//!
//! Pure data: no I/O. The JSON Schema is generated from these types into `docs/config.schema.json`.

#![forbid(unsafe_code)]

pub mod config;
pub mod network;
pub mod profile;
mod schema;

pub use schema::{config_schema, config_schema_text};

/// `luz-config` format version this crate implements; it reads every `1.M` file with M ≤ its minor.
pub const CONFIG_VERSION: &str = "1.4";
