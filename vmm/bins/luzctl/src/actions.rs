// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What each command sends to `luzd` and how its answer is shown.

use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::args::Command;
use crate::render;
use crate::render_library;

/// Copies of a disk, a test boot of an image, a layer build that unpacks a package: minutes, not seconds.
pub(crate) const LONG_CALL: Duration = Duration::from_secs(20 * 60);

/// The answer of a command: the JSON for `--json` and the text otherwise.
pub struct Done {
    pub json: Value,
    pub text: String,
    /// The command printed its result while it ran (`streams start`): nothing is left to print.
    pub shown: bool,
    /// The exit code: an answer that says no (`image recipe check`, `proxies check`) is shown like any other.
    pub code: u8,
}

impl Done {
    pub fn new(json: Value, text: String) -> Done {
        Done {
            json,
            text,
            shown: false,
            code: 0,
        }
    }

    pub fn shown() -> Done {
        Done {
            shown: true,
            ..Done::new(Value::Null, String::new())
        }
    }

    /// What was given is wrong, as the answer says.
    pub fn refused(self) -> Done {
        Done {
            code: crate::code::USAGE,
            ..self
        }
    }

    /// What was asked about does not work, as the answer says.
    pub fn failed(self) -> Done {
        Done {
            code: crate::code::ERROR,
            ..self
        }
    }
}

pub(crate) fn done(json: Value, text: String) -> Done {
    Done::new(json, text)
}

pub(crate) fn device_done(json: Value) -> Done {
    let text = render::device(&json);
    done(json, text)
}

pub fn run(client: &Client, command: &Command, json: bool) -> Result<Done, RpcError> {
    match command {
        Command::Version | Command::Help | Command::HelpOf(_) => {
            Ok(done(Value::Null, String::new()))
        }
        Command::Device { device, action } => {
            crate::actions_device::run(client, device, action, json)
        }
        Command::HostCheck { refresh } => {
            let params = json!({ "refresh": refresh });
            let report = client.call_with_timeout("host.check", Some(params), LONG_CALL)?;
            Ok(done(report.clone(), crate::render_host::check(&report)))
        }
        Command::StreamsList | Command::StreamsStart { .. } | Command::StreamsStop { .. } => {
            crate::actions_streams::run(client, command, json)
        }
        Command::Pull(command) => crate::actions_pull::run(client, command),
        Command::ImagesPrepare { image, action } => {
            crate::actions_prepare::run(client, image, *action)
        }
        Command::Recipe(command) => crate::actions_recipe::run(client, command),
        Command::Snapshots(command) => crate::actions_snapshots::run(client, command),
        Command::Access(command) => crate::actions_access::run(client, command),
        Command::Proxies(command) => crate::actions_proxies::run(client, command),
        Command::NetworkOperators { country } => {
            let params = country
                .as_ref()
                .map_or(json!({}), |c| json!({ "country": c }));
            let list = client.call("network.operators", Some(params))?;
            Ok(done(list.clone(), render_library::operators(&list)))
        }
        Command::ProfilesList => {
            let list = client.call("profiles.list", None)?;
            Ok(done(list.clone(), render_library::profiles(&list)))
        }
        Command::ServiceStatus
        | Command::ServiceStop { .. }
        | Command::ImagesList
        | Command::ImagesImport { .. }
        | Command::ImagesRm { .. }
        | Command::LayersList
        | Command::LayersAdd { .. }
        | Command::LayersRm { .. }
        | Command::LayersRefresh { .. } => library(client, command),
        _ => crate::actions_devices::run(client, command),
    }
}

fn import_params(path: &str, base: Option<&str>, id: Option<&str>, check_boot: bool) -> Value {
    // The service has a working folder of its own.
    let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let mut params = json!({ "path": path, "check_boot": check_boot });
    for (member, value) in [("base", base), ("id", id)] {
        if let Some(value) = value {
            params[member] = json!(value);
        }
    }
    params
}

/// `service …`, `images …` and `layers …`.
fn library(client: &Client, command: &Command) -> Result<Done, RpcError> {
    let call = |method: &str, params: Value| client.call(method, Some(params));
    Ok(match command {
        Command::ServiceStatus => {
            let info = client.call("service.info", None)?;
            done(info.clone(), render_library::service(&info))
        }
        Command::ServiceStop { stop_devices } => {
            let result = call("service.shutdown", json!({ "stop_devices": stop_devices }))?;
            done(result, "the service stops".into())
        }
        Command::ImagesList => {
            let list = client.call("images.list", None)?;
            done(list.clone(), render_library::images(&list))
        }
        Command::ImagesImport {
            path,
            base,
            id,
            check_boot,
        } => {
            let params = import_params(path, base.as_deref(), id.as_deref(), *check_boot);
            let image = client.call_with_timeout("images.import", Some(params), LONG_CALL)?;
            done(image.clone(), render::fields(&image))
        }
        Command::ImagesRm { image } => {
            let result = call("images.delete", json!({ "image": image }))?;
            done(result, format!("deleted {image}"))
        }
        Command::LayersList => {
            let list = client.call("layers.list", None)?;
            done(list.clone(), render_library::layers(&list))
        }
        Command::LayersAdd { path, name } => {
            let mut params = json!({ "path": path });
            if let Some(name) = name {
                params["name"] = json!(name);
            }
            let layer = client.call_with_timeout("layers.add", Some(params), LONG_CALL)?;
            done(layer.clone(), render::fields(&layer))
        }
        Command::LayersRm { layer } => {
            let result = call("layers.delete", json!({ "layer": layer }))?;
            done(result, format!("deleted {layer}"))
        }
        Command::LayersRefresh {
            layer,
            device,
            name,
        } => {
            let mut params = json!({ "layer": layer, "device": device });
            if let Some(name) = name {
                params["name"] = json!(name);
            }
            let layer = client.call_with_timeout("layers.refresh", Some(params), LONG_CALL)?;
            done(layer.clone(), render::fields(&layer))
        }
        _ => done(Value::Null, String::new()),
    })
}

pub(crate) fn failure(kind: &str, message: &str) -> RpcError {
    RpcError {
        kind: kind.into(),
        message: message.into(),
        error: None,
    }
}
