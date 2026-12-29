// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! macOS Hypervisor.framework backend: VM, vCPU, GIC (`hv_gic`), timer, system registers, exits.
//!
//! Compiled only when `target_os = "macos"`; empty elsewhere.

#![cfg(target_os = "macos")]
