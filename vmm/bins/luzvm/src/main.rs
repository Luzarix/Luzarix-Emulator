// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzvm` — the runtime of one device (ADR 0027).
//!
//! Thin main: `run` runs a device until its VM ends, `clone` copies a stopped device, `snapshot` saves and loads one
//! that is off (ADR 0040), `graphics check` and `gpu-probe` are the graphics choice (ADR 0018), `video-decoder` is the
//! process that decodes the videos of a running device's apps (ADR 0041), `probe` checks the host's hypervisor.
//! Everything else lives in
//! the crates.

#![forbid(unsafe_code)]

mod board;
mod graphics;

use std::fmt::Display;
use std::path::Path;
use std::process::ExitCode;

use luz_device::saved::{self, at_rest};
use luz_device::spec::DeviceSpec;
use luz_platform::environment;
use serde::Serialize;

const USAGE: &str = "\
usage: luzvm run <device.json>
       luzvm clone <source folder> <target folder>
       luzvm snapshot save|load <device folder> <name>
       luzvm graphics check --crosvm <exe> --cache <folder> [--refresh]
       luzvm gpu-probe <gfxstream backend> <gpu index>
       luzvm video-decoder <pipe> [<formats>]
       luzvm probe
       luzvm --version";
/// The run that loads a saved state (ADR 0040).
const GO_ON: &str = "run-saved";
/// Exit code of a wrong command line and of a device that could not start.
const NOT_STARTED: u8 = 2;

fn main() -> ExitCode {
    // Before anything is started: it holds a password, and no other process is to get it.
    let proxy = environment::take(board::PROXY_ENV);
    // For the graphics check and crosvm alike.
    luz_graphics::leave_out_foreign_layers();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["run", spec] => run(Path::new(spec), false, proxy),
        // Only `run` starts this.
        [GO_ON, spec] => run(Path::new(spec), true, proxy),
        ["clone", source, target] => clone(Path::new(source), Path::new(target)),
        ["snapshot", "save", device, name] => done(at_rest::save(Path::new(device), name)),
        ["snapshot", "load", device, name] => done(at_rest::load(Path::new(device), name)),
        ["graphics", "check", options @ ..] => graphics_check(options),
        // The check reads this process's stdout: nothing else may run or print here.
        ["gpu-probe", backend, _] => std::process::exit(graphics::probe(backend)),
        ["video-decoder", pipe] => video_decoder(pipe, None),
        ["video-decoder", pipe, known] => video_decoder(pipe, Some(known)),
        ["probe"] => probe(),
        ["--version"] => {
            println!("luzvm {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    report(USAGE);
    ExitCode::from(NOT_STARTED)
}

/// Runs the device of `path` until its VM ends; errors go to stderr (`runtime.err` of the device folder).
///
/// A device with a saved state goes on from it in a process of its own (`go_on`). When the state cannot be loaded, that
/// process ends with all it opened, and this one boots the device. `proxy`: the address of its proxy of the service's list.
fn run(path: &Path, go_on: bool, proxy: Option<String>) -> ExitCode {
    // crosvm gets only the stdio it is given, never this process's.
    luz_platform::process::private_std_handles();
    // Without it the device still runs, but a runtime that crashes leaves crosvm behind.
    if let Err(error) = luz_platform::process_tree::end_with_this_process() {
        report(&format!("crosvm may outlive this runtime: {error}"));
    }
    // The guest's HALs wait on deadlines (the RIL gives the modem 2 s, the GNSS HAL 20 ms): a busy host must not
    // starve this process. Without the right to raise it the device still runs.
    let _ = luz_platform::priority::raise_above_normal();
    let spec = match DeviceSpec::load(path) {
        Ok(spec) => spec,
        Err(error) => {
            report(&error.to_string());
            return ExitCode::from(NOT_STARTED);
        }
    };
    if !go_on && saved::waits(&spec) {
        match run_saved(path, proxy.as_deref()) {
            Ok(code) if !saved::load_failed(&spec.device_dir) => std::process::exit(code),
            Ok(_) => {}
            // Without a second process this one tries.
            Err(error) => report(&format!("{GO_ON}: {error}")),
        }
    }
    let hooks = match board::hooks(proxy) {
        Ok(hooks) => hooks,
        Err(error) => {
            report(&error);
            return ExitCode::from(NOT_STARTED);
        }
    };
    // The VM's own code, also one above 255 (a Windows status), is this process's.
    std::process::exit(luz_device::run::run(spec, hooks))
}

/// Runs the device of `path` from its saved state to its end; the exit code.
fn run_saved(path: &Path, proxy: Option<&str>) -> std::io::Result<i32> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    if let Some(proxy) = proxy {
        command.env(board::PROXY_ENV, proxy);
    }
    let status = command.arg(GO_ON).arg(path).status()?;
    Ok(status.code().unwrap_or(-1))
}

/// Copies a stopped device's disk into an empty folder; prints what it copied as JSON.
fn clone(source: &Path, target: &Path) -> ExitCode {
    done(luz_device::clone::clone(source, target))
}

/// Prints what a command made as JSON, or why it failed.
fn done(result: Result<impl Serialize, impl Display>) -> ExitCode {
    let text = result
        .map_err(|error| error.to_string())
        .and_then(|made| serde_json::to_string(&made).map_err(|error| error.to_string()));
    match text {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            report(&error);
            ExitCode::FAILURE
        }
    }
}

/// Decodes the videos of one device; started by its runtime.
fn video_decoder(pipe: &str, known: Option<&str>) -> ExitCode {
    match luz_video::process::run(pipe, known) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

/// An error on stderr, where a command line and the service (`runtime.err`) read it.
#[allow(clippy::print_stderr)]
fn report(message: &str) {
    eprintln!("{message}");
}

/// Prints the host's GPUs and what `auto` would use (`HostGpu` of lea/1) as JSON.
fn graphics_check(options: &[&str]) -> ExitCode {
    match graphics::check(options) {
        None => usage(),
        Some(Ok(found)) => {
            println!("{found}");
            ExitCode::SUCCESS
        }
        Some(Err(error)) => {
            report(&error);
            ExitCode::FAILURE
        }
    }
}

/// Prints one JSON line per probe result (the LVMP `probe` result type); exit code 1 when one fails.
fn probe() -> ExitCode {
    let results = luz_probe::run_all();
    for result in &results {
        match serde_json::to_string(result) {
            Ok(line) => println!("{line}"),
            Err(error) => println!("{{\"name\":\"encode\",\"ok\":false,\"detail\":\"{error}\"}}"),
        }
    }
    if results.iter().all(|result| result.ok) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
