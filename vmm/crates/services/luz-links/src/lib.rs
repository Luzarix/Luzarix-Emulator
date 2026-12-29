// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Host ends of the board's channels: touch and keyboard, the ADB bridge, vsock sinks, the luz-net child (ADR 0027).
//!
//! - [`input`]: the virtio-input touchscreen and keyboard (crosvm connects to pipes this side serves), with
//!   human timing; [`keys`]: the US layout and Linux key names.
//! - [`adb`]: `127.0.0.1:<port>` to the guest's adbd over host-initiated vsock.
//! - [`sinks`]: the guest-initiated vsock services (lights, tombstones).
//! - [`netstack`]: the `luz-net` child (ADR 0024) and proxy URLs.

#![forbid(unsafe_code)]

pub mod adb;
mod adb_traffic;
pub mod gamepad;
pub mod input;
pub mod keys;
pub mod netstack;
mod proxy;
mod random;
pub mod sinks;
mod touch;

pub use gamepad::Gamepad;
pub use input::{Contact, Event, InputDevice, Keyboard, Touchscreen};
pub use keys::{linux_key, untypeable};
pub use netstack::{NetError, NetStack, ProxyError, proxy_url, redacted};
