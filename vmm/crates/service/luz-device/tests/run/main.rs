// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `run::run` from start to end over a stand-in for crosvm: the boot, the LVMP endpoint, how each end is reported.
//!
//! The runtime starts `device.json`'s `crosvm` with crosvm's arguments; here that is this test program itself, which
//! then plays crosvm (`stand_in`).
// Every function here is a test's, but none carries `#[test]` (`clippy.toml` allows `unwrap` only there).
#![allow(clippy::unwrap_used)]

#[cfg(windows)]
mod cases;
#[cfg(windows)]
mod client;
#[cfg(windows)]
mod running;
#[cfg(windows)]
mod saved_cases;
#[cfg(windows)]
mod stand_in;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "run-mp") {
        return stand_in::play(&args);
    }
    if ["suspend", "resume", "snapshot"].contains(&args.get(1).map_or("", String::as_str)) {
        return stand_in::control(&args[1..]);
    }
    if args.get(1).is_some_and(|arg| arg == running::APART) {
        return running::run_apart(&args[2]);
    }
    harness(&args[1..]);
    std::process::ExitCode::SUCCESS
}

/// The part of the standard harness's command line that `cargo test` and nextest use: `--list` (with `--ignored`:
/// none is) and the names of the cases to run, whole with `--exact`. A failed case panics.
#[cfg(windows)]
fn harness(args: &[String]) {
    let given = |option: &str| args.iter().any(|arg| arg == option);
    if given("--list") {
        for (name, _) in cases().filter(|_| !given("--ignored")) {
            println!("{name}: test");
        }
        return;
    }
    let is_value =
        |at: usize| at > 0 && ["--format", "--test-threads"].contains(&args[at - 1].as_str());
    let wanted: Vec<&String> = (0..args.len())
        .filter(|at| !args[*at].starts_with("--") && !is_value(*at))
        .map(|at| &args[at])
        .collect();
    let chosen = |name: &str| {
        wanted.is_empty()
            || wanted
                .iter()
                .any(|w| *w == name || (!given("--exact") && name.contains(w.as_str())))
    };
    let mut passed = 0;
    for (name, case) in cases().filter(|(name, _)| chosen(name)) {
        case();
        println!("test {name} ... ok");
        passed += 1;
    }
    println!("test result: ok. {passed} passed; 0 failed");
}

#[cfg(windows)]
fn cases() -> impl Iterator<Item = &'static (&'static str, fn())> {
    cases::CASES.iter().chain(saved_cases::CASES)
}

#[cfg(not(windows))]
fn main() {}
