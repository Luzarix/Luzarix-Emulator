// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `luzd` service's library (ADR 0010): where the user's data lives, the device records, the installed
//! images and their prepared disks, the user's layers, the list of proxies, the ADB port range and the runtime
//! settings. Files only; no processes.

#![forbid(unsafe_code)]

mod absent_values;
pub mod downloads;
pub mod ids;
pub mod images;
pub mod layers;
mod migrate;
pub mod paths;
pub mod prepared;
pub mod proxies;
pub mod records;
pub mod rules;
pub mod runtimes;
pub mod settings;
pub mod space;
