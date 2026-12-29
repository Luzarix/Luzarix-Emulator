// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Frame ring `lfr/1` (`docs/frames.md`, ADR 0006): the frames of a display in shared memory;
//! minor 1 also names shared GPU textures holding them (ADR 0017).
//!
//! The VM writes every flushed scanout frame into a slot of a named ring and wakes its consumers;
//! consumers (the emulator manager's screen, the host encoder) read the newest frame without a copy
//! in the guest and without encoding.

#![forbid(unsafe_code)]

mod error;
pub mod layout;
mod reader;
mod writer;

pub use error::FrameError;
pub use layout::{Format, TextureSet, consumer_event_name, fence_name, ring_name, texture_name};
pub use reader::{FrameMeta, FrameReader};
pub use writer::FrameWriter;
