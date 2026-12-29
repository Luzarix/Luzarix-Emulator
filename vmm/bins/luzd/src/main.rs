// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzd` — the per-user service of the Luzarix Emulator (ADR 0010, `docs/api.md`).
//!
//! Thin main: find the user's folders and endpoint, refuse to run twice, serve every client on its own
//! thread, exit after a quiet period with no running device and no client (or on `service.shutdown`).
//! `--background` starts the service on its own, outside of the caller's process tree, and ends: how clients start it (ADR 0050).
//! `--listen <address:port>` opens the API to the network as the setting `network.listen` does (ADR 0031).
//! `luzd encoder-probe …` is a child of the service: it tries one video encoder and ends (ADR 0048).

#![forbid(unsafe_code)]

mod log;

use std::ffi::OsStr;
use std::io::{ErrorKind, Write};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use luz_api::transport::pipe_name;
use luz_api::types::session::Problem;
use luz_library::paths::DataDirs;
use luz_library::settings::{self, Settings};
use luz_platform::pipe::{PipeListener, current_user_sid};
use luz_runner::luzvm;
use luz_server::service::Service;
use luz_server::{connection, network};
use luz_stream::encoders;

/// Default quiet period before the service exits.
const QUIET: Duration = Duration::from_secs(300);
const TICK: Duration = Duration::from_millis(500);
const USAGE: &str =
    "usage: luzd [--background] [--quiet-ms <milliseconds>] [--listen <address:port>] | --version";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("luzd {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args.first().map(String::as_str) == Some(encoders::SUBCOMMAND) {
        // `exit`, not a return: what the driver still does then is not waited for.
        std::process::exit(encoders::probe_child(&args[1..], &mut std::io::stdout()));
    }
    let background = args.first().is_some_and(|word| word == "--background");
    if background {
        args.remove(0);
    }
    // A word that is not understood starts nothing: `luzd --help` must not become the user's service.
    match unknown(&args) {
        None => {}
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some(word) => {
            // The log is not open yet, and whoever typed the word is at the console.
            let _ = writeln!(
                std::io::stderr(),
                "luzd: unknown argument `{word}`\n{USAGE}"
            );
            return ExitCode::from(2);
        }
    }
    if background {
        return in_background(&args);
    }
    let quiet = option(&args, "--quiet-ms")
        .and_then(|value| value.parse().ok())
        .map_or(QUIET, Duration::from_millis);
    match run(quiet, option(&args, "--listen")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            log::line(&format!("luzd: {message}"));
            ExitCode::FAILURE
        }
    }
}

/// Starts the service as a program of its own. A program that ends its child processes with it, or is ended together with
/// them, finds this one gone and the service without a parent: the devices of all clients go on.
fn in_background(args: &[String]) -> ExitCode {
    let words: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    let started =
        std::env::current_exe().and_then(|own| luz_platform::process::spawn_detached(&own, &words));
    match started {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "luzd: could not start: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The first word that is neither an option of the service nor the value of one.
fn unknown(args: &[String]) -> Option<&str> {
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--quiet-ms" | "--listen" => words.next(),
            other => return Some(other),
        };
    }
    None
}

/// The word after `name`; an option without one has an empty value, which nothing accepts.
fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let at = args.iter().position(|arg| arg == name)?;
    Some(args.get(at + 1).map_or("", String::as_str))
}

fn run(quiet: Duration, listen: Option<&str>) -> Result<(), String> {
    // The device runtimes started below get only the stdio they are given, never this process's console or pipes.
    luz_platform::process::private_std_handles();
    let dirs = DataDirs::of_user().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dirs.data).map_err(|e| e.to_string())?;
    log::open(&dirs.log());
    let endpoint = match std::env::var("LUZD_ENDPOINT") {
        Ok(endpoint) => endpoint,
        Err(_) => pipe_name(&current_user_sid().map_err(|e| e.to_string())?),
    };
    let mut listener = match PipeListener::bind(&endpoint) {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            log::line("another luzd serves this user; exiting");
            return Ok(());
        }
        Err(error) => return Err(format!("cannot listen on {endpoint}: {error}")),
    };
    let settings = Settings::load(&dirs.config, &dirs.data);
    let own = std::env::current_exe().ok();
    if let Some(own) = &own {
        encoders::probe_with(own.clone());
    }
    let named = settings::runtime_exe(&dirs.config);
    let runtime = luzvm::choose(settings.clone(), dirs.cache(), named, own.as_deref(), host);
    let name = runtime.name();
    let service = Service::new(dirs, settings, runtime);
    log::line(&format!(
        "luzd {} serves {endpoint} with {name}; {} devices, {} running",
        env!("CARGO_PKG_VERSION"),
        service.records().len(),
        service.supervisor.running().len()
    ));
    network::start(&service, listen, log::line);
    let watcher = service.clone();
    thread::spawn(move || watch_quiet(&watcher, quiet));
    loop {
        match listener.accept() {
            Ok(stream) => {
                let service = service.clone();
                thread::spawn(move || connection::serve(&service, stream));
            }
            Err(error) => {
                log::line(&format!("accept: {error}"));
                thread::sleep(TICK);
            }
        }
    }
}

/// What keeps this computer from running devices: its hypervisor (`docs/api.md`, "Readiness").
fn host() -> Option<Problem> {
    luz_probe::obstacle().map(|obstacle| Problem::new(obstacle.id, obstacle.message))
}

/// Ends the process after `quiet` with nothing running and nobody connected, or soon after a shutdown call.
fn watch_quiet(service: &Service, quiet: Duration) {
    let mut since = Instant::now();
    loop {
        thread::sleep(TICK);
        if service.shutdown_requested() {
            thread::sleep(TICK);
            log::line("shutdown requested; exiting");
            std::process::exit(0);
        }
        if !service.quiet() {
            since = Instant::now();
        } else if since.elapsed() >= quiet {
            log::line("quiet; exiting");
            std::process::exit(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_that_is_not_an_option_is_found() {
        let found = |line: &str| {
            let args: Vec<String> = line.split_whitespace().map(String::from).collect();
            unknown(&args).map(String::from)
        };
        assert_eq!(found(""), None);
        assert_eq!(found("--quiet-ms 5 --listen 127.0.0.1:0"), None);
        assert_eq!(found("--listen"), None);
        assert_eq!(found("--help").as_deref(), Some("--help"));
        assert_eq!(found("--quiet-ms 5 --listn x").as_deref(), Some("--listn"));
        assert_eq!(
            found("--listen=127.0.0.1:0").as_deref(),
            Some("--listen=127.0.0.1:0")
        );
    }
}
