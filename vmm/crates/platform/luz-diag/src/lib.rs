// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The diagnostic bundle (ADR 0045, `docs/diagnostics.md`): one zip with what an analysis of a device needs. This crate
//! picks the files of the device's folder, takes the ends of its logs, masks what nobody else should see and writes the
//! archive. Whoever asks for a bundle brings the documents only it knows (versions, the host check, the configuration).

#![forbid(unsafe_code)]

pub mod bundle;
pub mod device;
mod known;
pub mod mask;
mod rules;
pub mod tail;
