// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The luzarix-agent link and what runs through it: health, input method, screen keeper, render rate (ADR 0027).
//!
//! - [`AgentKey`]: the per-instance key on console port 13; [`AgentClient`]: the HMAC session over
//!   host-initiated vsock 9900 (ADR 0003). Services take the [`Agent`] trait, so tests use fakes.
//! - [`health`]: LVMP `vm.health` and `vm.health_issue` (ADR 0014); [`ime`]: the board's input method;
//!   [`screen`]: the screen keeper; [`render`]: the render rate (ADR 0022); [`transfer`]: apps and files into
//!   the guest (ADR 0032); [`events`]: the turned picture and the clipboard (ADR 0035); [`trace`]: a recording of what
//!   Android does (ADR 0045); [`ui_tree`]: what is on the screen (ADR 0005).
//!
//! Nothing here starts threads on its own except the documented `serve` / `start` functions; loops take a
//! [`Signal`] to stop.

#![forbid(unsafe_code)]

mod base64;
mod client;
mod error;
pub mod events;
pub mod frozen;
pub mod health;
mod hmac;
pub mod ime;
mod issues;
mod key;
mod link;
mod power_mode;
pub mod render;
pub mod screen;
mod signal;
mod tombstone;
pub mod trace;
pub mod transfer;
pub mod ui_tree;
mod values;

#[cfg(test)]
mod testing;

pub use client::{
    AGENT_PORT, Agent, AgentClient, CALL_TIMEOUT, EVENTS_PORT, OnChange, TRANSFER_PORT,
};
pub use error::{AgentError, AgentErrorKind};
pub use hmac::{from_hex, hmac_sha256, to_hex};
pub use key::{AgentKey, KEY_PORT};
pub use link::{Closer, Connector, Link, PipeConnector};
pub use signal::Signal;

/// A log line callback of the caller (the runtime writes it to `runtime.jsonl`).
pub type Log = std::sync::Arc<dyn Fn(&str) + Send + Sync>;
