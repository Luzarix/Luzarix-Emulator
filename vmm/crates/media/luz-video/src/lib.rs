// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The videos of a device's apps, decoded by this computer's graphics card (ADR 0041, `docs/video.md`).
//!
//! The streams come from apps and web pages and go through a parser of Windows and a driver, so they are decoded in a process
//! of their own ([`process::run`], `luzvm video-decoder`). The device's runtime keeps that process ([`VideoDecoding`]): when
//! one ends, a new one takes its place, and the device goes on.

#![forbid(unsafe_code)]

mod intake;
mod keeper;
mod ledger;
pub mod process;
mod session;
mod wire;

pub use keeper::{Log, Status, VideoDecoding};
pub use luz_platform::media::decoder::Codec;

/// The host's vsock port the device connects to.
pub const HOST_PORT: u32 = 9904;

/// `avc,hevc` as both processes and the device write a list of formats.
fn names(codecs: &[Codec]) -> String {
    let names: Vec<&str> = codecs.iter().map(|codec| codec.name()).collect();
    names.join(",")
}

fn codecs(names: &str) -> Vec<Codec> {
    names.split(',').filter_map(Codec::from_name).collect()
}
