// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One running device (ADR 0027): the spec (`device.json`), assembly (OS disk, initrd, bootconfig, kernel command
//! line), wallpaper, the crosvm command line and process, console, boot progress, exit file, clone, and the LVMP
//! handlers. `run::run` is what `luzvm run` does; the host services plug in through `run::Hooks`.

#![forbid(unsafe_code)]

pub mod assemble;
pub mod boot;
pub mod bootconfig;
pub mod clone;
pub mod console;
pub mod crash;
pub mod crosvm_log;
pub mod device;
pub mod disk;
pub mod display;
pub mod drawing;
mod end;
pub mod exit;
pub mod gpt;
pub mod handlers;
mod launch;
pub mod log;
mod pipe_thread;
pub mod run;
mod run_before;
pub mod saved;
pub mod sparse;
pub mod spec;
pub mod vm;
pub mod wallpaper;
