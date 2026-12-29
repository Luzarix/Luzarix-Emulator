// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The graphics choice of a device (ADR 0018): host GPUs, the functional check, kept results.
//!
//! - [`resolve`]: a device's mode before its VM starts; [`record_failure`], [`record_loss`] after it ended;
//! - [`survey`]: the host's `HostGpu` (`graphics check`);
//! - [`probe_child`]: the body of the `gpu-probe` subcommand;
//! - [`leave_out_foreign_layers`]: no recorder's or overlay's code between gfxstream and the driver;
//! - [`Host`]: what is asked of the system ([`SystemHost`]; tests give their own).

#![forbid(unsafe_code)]

pub mod cache;
mod child;
mod gpu;
mod host;
mod layers;
pub mod probe;
mod resolve;
pub mod rules;
mod survey;

pub use child::{SELECT_GPU, SUBCOMMAND, TIMEOUT, probe_child};
pub use gpu::{Gpu, Kind, VK_API_1_1, driver_text, version_text};
pub use host::{ChildEnd, Host, SystemHost};
pub use layers::leave_out_foreign_layers;
pub use luz_platform::dxgi::VideoMemory;
pub use luz_platform::vulkan::PhysicalDevice;
pub use probe::Probe;
pub use resolve::{Device, GraphicsError, Mode, Resolution, record_failure, record_loss, resolve};
pub use survey::{BACKEND, Memory, Survey, Tier, choose, survey};
