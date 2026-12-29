// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `luzctl` — the command line of the Luzarix Emulator: every call of the service API `lea/1` from scripts
//! (`luzctl/README.md`).
//!
//! Thin main: parse the command line, connect to `luzd` (starting it when it does not run), run the command,
//! print text or `--json`, exit with a stable code.

#![forbid(unsafe_code)]

mod actions;
mod actions_access;
mod actions_device;
mod actions_devices;
mod actions_diagnose;
mod actions_prepare;
mod actions_proxies;
mod actions_pull;
mod actions_recipe;
mod actions_snapshots;
mod actions_streams;
mod actions_transfer;
mod args;
mod args_access;
mod args_config;
mod args_devices;
mod args_diagnose;
mod args_library;
mod args_prepare;
mod args_proxies;
mod args_pull;
mod args_recipe;
mod args_snapshots;
mod args_streams;
mod args_words;
mod reference;
mod render;
mod render_host;
mod render_library;
mod render_proxies;
mod render_streams;
mod screenshot;
mod transfer_plan;

use std::process::ExitCode;
use std::time::Duration;

use luz_api_client::{Client, RpcError};

use crate::args::Command;
use crate::args_recipe::RecipeCommand;

const CLIENT: &str = concat!("luzctl/", env!("CARGO_PKG_VERSION"));
const USAGE: &str = "usage: luzctl [--json] service status|stop
       luzctl [--json] host check [--refresh]
       luzctl [--json] catalog [--refresh]
       luzctl [--json] images list|pull|import|prepare|rm
       luzctl [--json] image recipe init|check|build <folder>
       luzctl [--json] runtime list|pull
       luzctl [--json] pull cancel <item>
       luzctl [--json] profiles list
       luzctl [--json] layers list|add|rm
       luzctl [--json] devices list|create|edit|rm|clone|start|stop|suspend|kill
       luzctl [--json] snapshot list|save|load|delete <device>
       luzctl [--json] device <device> info|tap|swipe|text|key|screenshot|install|put|diagnose|call
       luzctl [--json] streams list|start|stop
       luzctl [--json] network operators [--country CC]
       luzctl [--json] proxies [list]|add|import|update|delete|check|rotate
       luzctl [--json] access list|add|remove|on|off
       luzctl --version
The options of a group: luzctl devices --help
Reference: luzctl/README.md in the Luzarix Emulator repository.";

/// Exit codes (stable, `luzctl/README.md`).
mod code {
    pub const ERROR: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const UNREACHABLE: u8 = 3;
    pub const NOT_FOUND: u8 = 4;
    pub const CONFLICT: u8 = 5;
    pub const FORCE_REQUIRED: u8 = 6;
    pub const STATE: u8 = 7;
    pub const NOT_SUPPORTED: u8 = 8;
    pub const TIMEOUT: u8 = 9;
    pub const DOWNLOAD: u8 = 10;
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let invocation = match args::parse(&args) {
        Ok(invocation) => invocation,
        Err(message) => {
            report(&message);
            return ExitCode::from(code::USAGE);
        }
    };
    match invocation.command {
        Command::Version => {
            println!("luzctl {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Command::Help => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Command::HelpOf(text) => {
            println!("{text}");
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let result = match &invocation.command {
        Command::Recipe(RecipeCommand::Init { folder }) => actions_recipe::init(folder),
        command @ (Command::ServiceStatus | Command::ServiceStop { .. }) => {
            about_the_service(command, invocation.json)
        }
        command => connect().and_then(|client| actions::run(&client, command, invocation.json)),
    };
    match result {
        Ok(done) if done.shown => ExitCode::SUCCESS,
        Ok(done) if invocation.json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&done.json).unwrap_or_default()
            );
            ExitCode::from(done.code)
        }
        Ok(done) => {
            println!("{}", done.text);
            ExitCode::from(done.code)
        }
        Err(error) => {
            let detail = match error.kind.as_str() {
                // The address that could not be read or did not match (ADR 0028).
                "download" => error
                    .error
                    .as_ref()
                    .and_then(|e| e["data"]["detail"].as_str()),
                _ => None,
            };
            let detail = detail.map(|d| format!(": {d}")).unwrap_or_default();
            report(&format!("{}{detail} ({})", error.message, error.kind));
            ExitCode::from(exit_code(&error.kind))
        }
    }
}

/// An error on stderr, where a command line reports them.
#[allow(clippy::print_stderr)]
fn report(message: &str) {
    eprintln!("luzctl: {message}");
}

/// `service status` and `service stop`: neither starts a service that does not run.
fn about_the_service(command: &Command, as_json: bool) -> Result<actions::Done, RpcError> {
    let endpoint = std::env::var("LUZD_ENDPOINT").ok();
    match Client::connect_running(endpoint.as_deref(), CLIENT, &[])? {
        Some(client) => actions::run(&client, command, as_json),
        None if matches!(command, Command::ServiceStop { .. }) => {
            let text = "the service does not run".into();
            Ok(actions::Done::new(serde_json::json!({}), text))
        }
        None => Err(RpcError::transport("the service does not run")),
    }
}

/// The user's service, or the endpoint in `LUZD_ENDPOINT` (tests, a service in another folder; never started).
fn connect() -> Result<Client, RpcError> {
    let events = [
        "device.state",
        "stream.state",
        "pull.progress",
        "image.prepare_progress",
        "layer.add_progress",
    ];
    match std::env::var("LUZD_ENDPOINT") {
        Ok(endpoint) => Client::connect_to(&endpoint, CLIENT, &events, Duration::from_secs(5)),
        Err(_) => Client::connect(CLIENT, &events),
    }
}

fn exit_code(kind: &str) -> u8 {
    match kind {
        "transport" => code::UNREACHABLE,
        "not_found" => code::NOT_FOUND,
        "conflict" => code::CONFLICT,
        "force_required" => code::FORCE_REQUIRED,
        "vm_state" => code::STATE,
        "not_supported" | "method_not_found" | "incompatible" => code::NOT_SUPPORTED,
        "timeout" | "busy" => code::TIMEOUT,
        "download" => code::DOWNLOAD,
        "invalid_params" | "invalid_request" => code::USAGE,
        _ => code::ERROR,
    }
}
