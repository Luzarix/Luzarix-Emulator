// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! LVMP (`lvmp/1`): the protocol types and decoding (`protocol`) and the server core with its named-pipe transport
//! (`server`, ADR 0027). The method handlers of a device live in `luz-device`.

#![forbid(unsafe_code)]

pub mod protocol;
pub mod server;
