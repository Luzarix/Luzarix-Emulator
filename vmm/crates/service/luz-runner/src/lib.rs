// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `luzd` service's runner (ADR 0010): device runtimes behind the `Runtime` trait (`luzvm`), one LVMP session per running device, and the supervisor that starts, adopts, stops and follows them.

#![forbid(unsafe_code)]

#[cfg(feature = "fake")]
pub mod fake;
mod left_over;
pub mod luzvm;
pub mod lvmp;
pub mod proxy_check;
mod region;
mod report;
pub mod runtime;
pub mod settling;
mod spawn;
pub mod spec;
pub mod supervisor;
mod suspend;
mod watch;

pub use left_over::end_left_over;
