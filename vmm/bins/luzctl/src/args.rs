// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The command line (`luzctl/README.md`): `luzctl [--json] <group> <command> [arguments] [options]`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::args_access::AccessCommand;
use crate::args_diagnose::Diagnose;
use crate::args_prepare::PrepareAction;
use crate::args_proxies::ProxyCommand;
use crate::args_pull::PullCommand;
use crate::args_recipe::RecipeCommand;
pub(crate) use crate::args_words::Words;

#[derive(Debug, Clone, PartialEq)]
pub struct Invocation {
    /// Print results as JSON (the API's own shapes) instead of text.
    pub json: bool,
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Version,
    Help,
    /// `<group> --help`: the commands of the group.
    HelpOf(String),
    ServiceStatus,
    ServiceStop {
        stop_devices: bool,
    },
    HostCheck {
        refresh: bool,
    },
    ImagesList,
    ImagesImport {
        path: String,
        base: Option<String>,
        id: Option<String>,
        check_boot: bool,
    },
    ImagesPrepare {
        image: String,
        action: PrepareAction,
    },
    /// `image recipe …`.
    Recipe(RecipeCommand),
    /// `catalog`, `images pull`, `runtime …`, `pull …`.
    Pull(PullCommand),
    NetworkOperators {
        country: Option<String>,
    },
    ProfilesList,
    Access(AccessCommand),
    Proxies(ProxyCommand),
    ImagesRm {
        image: String,
    },
    LayersList,
    LayersAdd {
        path: String,
        name: Option<String>,
    },
    LayersRm {
        layer: String,
    },
    LayersRefresh {
        layer: String,
        device: String,
        name: Option<String>,
    },
    DevicesList,
    DevicesCreate {
        name: String,
        labels: BTreeMap<String, String>,
        config: Value,
        /// Address, id or name (`--proxy`): looked up in the list of the service.
        proxy: Option<String>,
        /// Start from the image as it is, not from its prepared disk.
        plain: bool,
    },
    DevicesEdit {
        device: String,
        changes: Value,
        /// As of `DevicesCreate`; `none` takes the proxy away.
        proxy: Option<String>,
    },
    DevicesRm {
        device: String,
        force: bool,
    },
    DevicesClone {
        device: String,
        name: String,
    },
    DevicesStart {
        device: String,
        wait: bool,
        /// Boot a suspended device instead of going on.
        cold: bool,
    },
    DevicesStop {
        device: String,
        force: bool,
        timeout_ms: Option<u64>,
    },
    DevicesKill {
        device: String,
        force: bool,
    },
    Device {
        device: String,
        action: DeviceAction,
    },
    Snapshots(crate::args_snapshots::SnapshotCommand),
    StreamsList,
    StreamsStart {
        device: String,
        url: String,
        token: Option<String>,
        fps: Option<u64>,
        bitrate_kbps: Option<u64>,
        codec: Option<String>,
        sound: bool,
    },
    StreamsStop {
        stream: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeviceAction {
    Info,
    Tap {
        x: u32,
        y: u32,
    },
    Swipe {
        from: (u32, u32),
        to: (u32, u32),
    },
    Text(String),
    Key(String),
    Screenshot(PathBuf),
    Health,
    /// APKs to install (`app.install`).
    Install(Vec<String>),
    /// Files for Download (`file.put`).
    Put(Vec<String>),
    /// The diagnostic bundle (`devices.diagnose`).
    Diagnose(Diagnose),
    Call {
        method: String,
        params: Option<Value>,
    },
}

pub fn parse(args: &[String]) -> Result<Invocation, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let args: Vec<String> = args
        .iter()
        .filter(|arg| *arg != "--json")
        .cloned()
        .collect();
    let (group, rest) = match args.split_first() {
        Some((group, rest)) => (group.as_str(), rest),
        None => {
            return Ok(Invocation {
                json,
                command: Command::Help,
            });
        }
    };
    let asked = rest.iter().any(|word| word == "--help") || rest.first().is_some_and(|w| w == "-h");
    if let Some(text) = asked.then(|| crate::reference::of_group(group)).flatten() {
        return Ok(Invocation {
            json,
            command: Command::HelpOf(text),
        });
    }
    let command = match group {
        "--version" | "version" => Command::Version,
        "--help" | "help" | "-h" => Command::Help,
        "service" => service(rest)?,
        "host" => host(rest)?,
        "image" | "images" => crate::args_library::images(rest)?,
        "catalog" => crate::args_pull::catalog(rest)?,
        "runtime" => crate::args_pull::runtime(rest)?,
        "pull" => crate::args_pull::pull(rest)?,
        "network" => crate::args_pull::network(rest)?,
        "profiles" => crate::args_library::profiles(rest)?,
        "access" => crate::args_access::access(rest)?,
        "proxies" => crate::args_proxies::proxies(rest)?,
        "layers" => crate::args_library::layers(rest)?,
        "devices" => crate::args_devices::devices(rest)?,
        "device" => crate::args_devices::device(rest)?,
        "snapshot" | "snapshots" => crate::args_snapshots::snapshots(rest)?,
        "streams" => crate::args_streams::streams(rest)?,
        other => return Err(format!("unknown command `{other}`; see `luzctl help`")),
    };
    Ok(Invocation { json, command })
}

fn service(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl service status|stop")?;
    let mut words = Words::split(rest)?;
    match verb.as_str() {
        "status" => words
            .finish(0, "service status")
            .map(|_| Command::ServiceStatus),
        "stop" => {
            let stop_devices = words.flag("--stop-devices");
            words.finish(0, "service stop [--stop-devices]")?;
            Ok(Command::ServiceStop { stop_devices })
        }
        other => Err(format!("unknown service command `{other}`")),
    }
}

fn host(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl host check [--refresh]")?;
    let mut words = Words::split(rest)?;
    match verb.as_str() {
        "check" => {
            let refresh = words.flag("--refresh");
            words.finish(0, "host check [--refresh]")?;
            Ok(Command::HostCheck { refresh })
        }
        other => Err(format!("unknown host command `{other}`")),
    }
}

/// `key=value` labels.
pub(crate) fn labels(pairs: Vec<String>) -> Result<BTreeMap<String, String>, String> {
    pairs
        .into_iter()
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => Ok((key.to_string(), value.to_string())),
            None => Err(format!("a label is key=value, not `{pair}`")),
        })
        .collect()
}

/// The empty `luz-config` 1.3 a device starts from.
pub(crate) fn base_config() -> Value {
    json!({ "luz_config": "1.3", "profile": "testing" })
}
