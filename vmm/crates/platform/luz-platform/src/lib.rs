// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! OS facilities: power events, processor shares of processes, unicode and long paths, process group,
//! shared-memory sections and events between processes, local endpoints (named pipes) and lines from them, detached processes,
//! the host's video encoder, speakers and microphone, webcams and pictures, room on a volume, logs with a bound, the
//! computer's addresses, secrets sealed for the user.

pub mod addresses;
#[cfg(windows)]
mod com;
pub mod disk;
pub mod dxgi;
pub mod environment;
pub mod file;
pub mod gfxstream;
#[cfg(windows)]
mod library;
pub mod lines;
pub mod log_file;
pub mod media;
pub mod pictures;
pub mod pipe;
pub mod priority;
pub mod process;
pub mod process_tree;
#[cfg(windows)]
mod processes;
pub mod processor;
pub mod protect;
#[cfg(windows)]
pub mod registry;
pub mod room;
pub mod shared;
pub mod sound;
pub mod system;
pub mod time_zone;
pub mod usage;
#[cfg(windows)]
pub mod vc_runtime;
pub mod vulkan;
