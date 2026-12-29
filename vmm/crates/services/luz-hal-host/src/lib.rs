// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Host ends of the guest HALs (ADR 0027), Cuttlefish-compatible: the modem simulator with SMS PDUs, GNSS,
//! sensors, battery. Protocol logic works over `Read + Write`; `wire` connects it to the board's pipes.

#![forbid(unsafe_code)]

pub mod battery;
pub mod clock;
pub mod gnss;
pub mod modem;
pub mod sensors;
pub mod sms;
#[cfg(test)]
mod tests;
pub mod wire;
pub mod zones;

pub use luz_signals::{Error, ErrorKind};
