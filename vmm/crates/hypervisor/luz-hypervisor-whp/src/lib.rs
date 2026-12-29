// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows Hypervisor Platform backend: partition, vCPU, APIC in the hypervisor, Hyper-V synthetic features, CPUID, MMIO emulation, exits.
//!
//! Compiled only when `windows`; empty elsewhere.
//!
//! Stage A1 has the pieces the functional probe needs: partition, guest RAM, one vCPU,
//! exits. The `luz-hypervisor` traits are implemented over them at stage A4 (after ADR 0001).

#![cfg(windows)]

mod capability;
mod error;
mod guest_ram;
mod partition;
pub mod probe;
mod vcpu;

pub use capability::{Obstacle, hypervisor_present, obstacle};
pub use error::WhpError;
