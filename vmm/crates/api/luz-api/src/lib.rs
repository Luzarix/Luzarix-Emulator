// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Service API `lea/1` (`docs/api.md`, ADR 0010): what clients (the manager, `luzctl`, client libraries, the
//! Workflow Builder engine) send to `luzd`, the per-user service that owns devices and images.
//!
//! Pure data: types, the method and event tables, endpoint names and the JSON Schema generated from them
//! (`docs/api.schema.json`). Device control itself stays LVMP (`device.call`).

#![forbid(unsafe_code)]

pub mod protocol;
pub mod transport;
pub mod types;
