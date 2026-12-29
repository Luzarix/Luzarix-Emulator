// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `luzd` service's API server (ADR 0010, `docs/api.md`): one thread per connection, `session.hello`,
//! the methods, the events to subscribed clients and the ownership rules; over the network only when the user
//! switched it on (ADR 0031).

#![forbid(unsafe_code)]

pub mod builds;
mod cache;
mod compat;
pub mod connection;
mod failed;
pub mod holds;
pub mod hub;
pub mod imports;
mod limit_costs;
mod limits;
mod methods;
pub mod network;
mod outbox;
pub mod prepares;
mod proxies;
pub mod pulls;
mod remote;
mod restart;
pub mod service;
mod session;
mod starters;
mod stream_codec;
mod stream_sound;
mod streams;
pub mod with_client;
