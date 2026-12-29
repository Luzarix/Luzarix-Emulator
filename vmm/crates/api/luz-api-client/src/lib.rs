// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Rust client of the service API `lea/1` (`docs/api.md`): used by `luzctl`, the manager and tests. Also the
//! JSON-RPC line connection the service itself uses for LVMP.

#![forbid(unsafe_code)]

pub mod client;
pub mod recipe_example;
pub mod rpc;

pub use client::Client;
pub use rpc::RpcError;
