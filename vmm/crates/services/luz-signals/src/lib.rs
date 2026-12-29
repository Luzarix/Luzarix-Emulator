// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Pure signal models of the device runtime (ADR 0027): motion, places, battery charge, the network
//! choice (`network.json`, operators), network-condition presets. No I/O except their JSON state files.

#![forbid(unsafe_code)]

pub mod battery;
pub mod error;
pub mod motion;
pub mod netconditions;
pub mod network;
pub mod operators;
pub mod places;
pub mod random;
pub mod subscriber;
#[cfg(test)]
mod tests;

pub use error::{Error, ErrorKind};
