// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `access …`: who may use the service over the network (ADR 0031), and what for (ADR 0044).

use std::io::{BufRead, IsTerminal};

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::Done;
use crate::args_access::AccessCommand;
use crate::render::{ago, pairs, table};

pub fn run(client: &Client, command: &AccessCommand) -> Result<Done, RpcError> {
    match command {
        AccessCommand::List => {
            let access = client.call("access.list", None)?;
            let devices = client.call("devices.list", None)?;
            let text = format!(
                "{}\n\n{}",
                network(&access["network"]),
                tokens(&access["tokens"], &devices["devices"])
            );
            Ok(Done::new(access, text))
        }
        AccessCommand::Add {
            name,
            rights,
            devices,
        } => add(client, name, rights.as_deref(), devices),
        AccessCommand::Network(choice) => {
            let state = client.call("access.set_network", Some(choice.clone()))?;
            let mut text = network(&state);
            if choice["listen"].is_null() {
                text = "the network is off; its connections ended".into();
            }
            Ok(Done::new(state, text))
        }
        AccessCommand::Remove { name } => {
            let result = client.call("access.remove", Some(json!({ "name": name })))?;
            let text = format!("removed {name}; its connections ended");
            Ok(Done::new(result, text))
        }
    }
}

fn add(
    client: &Client,
    name: &str,
    rights: Option<&str>,
    devices: &[String],
) -> Result<Done, RpcError> {
    let rights = match rights {
        Some(rights) => rights.to_string(),
        None => ask(!devices.is_empty())?,
    };
    let mut params = json!({ "name": name, "rights": rights });
    if !devices.is_empty() {
        // By their ids: a name can go to another device.
        let id = |device: &String| {
            let info = client.call("devices.get", Some(json!({ "device": device })))?;
            Ok(info["id"].clone())
        };
        let ids: Result<Vec<Value>, RpcError> = devices.iter().map(id).collect();
        params["devices"] = json!(ids?);
    }
    let added = client.call("access.add", Some(params))?;
    let access = client.call("access.list", None)?;
    let may = match rights.as_str() {
        "view" => "see the devices and their screens",
        "control" => "see the devices, work in them, start and stop them",
        _ => "do everything with the devices, also create and delete them",
    };
    let whose = if devices.is_empty() { "" } else { " it names" };
    let may = may.replacen("the devices", &format!("the devices{whose}"), 1);
    let text = format!(
        "{}\n\nThis token is shown once. Whoever has it can {may}: keep it like a password.\n\n{}",
        added["token"].as_str().unwrap_or_default(),
        network(&access["network"])
    );
    Ok(Done::new(added, text))
}

#[allow(clippy::print_stderr)] // a question in the terminal; the answer to the command goes to stdout
fn say(text: &str) {
    eprint!("{text}");
}

/// Asks in the terminal what the token may do; `some`: it is for some devices, which leaves out `manage`.
fn ask(some: bool) -> Result<String, RpcError> {
    let refused = || RpcError {
        kind: "invalid_params".into(),
        message: "say what the token may do: `--rights view`, `control` or `manage`".into(),
        error: None,
    };
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return Err(refused());
    }
    let mut levels = vec!["control", "view", "manage"];
    say("What may a program with this token do?\n");
    say("  control  see the devices, work in them, start and stop them\n");
    say("  view     see the devices and their screens, nothing else\n");
    if some {
        levels.pop();
    } else {
        say("  manage   everything, also create, change and delete devices\n");
    }
    loop {
        say("Level [control]: ");
        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            return Err(refused());
        }
        match line.trim() {
            "" => return Ok("control".into()),
            level if levels.contains(&level) => return Ok(level.into()),
            other => say(&format!("`{other}` is none of {}\n", levels.join(", "))),
        }
    }
}

fn strings(list: &Value) -> String {
    let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
    let list: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
    list.join(", ")
}

/// The addresses of this computer a user may choose from, on a line of their own.
fn own_addresses(own: &Value) -> String {
    let own = own.as_array().map(Vec::as_slice).unwrap_or_default();
    let one = |own: &Value| {
        let address = own["address"].as_str()?;
        Some(match own["connection"].as_str() {
            Some(connection) => format!("{address} ({connection})"),
            None => address.into(),
        })
    };
    match own.iter().filter_map(one).collect::<Vec<String>>() {
        own if own.is_empty() => String::new(),
        own => format!("\nthis computer's addresses: {}", own.join(", ")),
    }
}

/// Where the service listens and what a client compares, or why it does not.
fn network(network: &Value) -> String {
    let Some(address) = network["listening"].as_str() else {
        return match network["problem"].as_str() {
            Some(problem) => format!("the network is off: {problem}"),
            None => format!(
                "the network is off: `luzctl access on <address:port>` switches it on{}",
                own_addresses(&network["computer_addresses"])
            ),
        };
    };
    let scheme = if network["tls"] == true { "wss" } else { "ws" };
    let mut rows = vec![("address", format!("{scheme}://{address}/lea/1"))];
    if let Some(fingerprint) = network["certificate_sha256"].as_str() {
        rows.push(("certificate SHA-256", fingerprint.into()));
    }
    if let Some(file) = network["certificate_file"].as_str() {
        rows.push(("certificate file", file.into()));
    }
    for (label, member) in [
        ("web pages", "origins"),
        ("host names", "hosts"),
        ("stream hosts", "stream_hosts"),
    ] {
        let values = strings(&network[member]);
        if !values.is_empty() {
            rows.push((label, values));
        }
    }
    pairs(&rows)
}

/// `all`, or the names of the devices a token is for.
fn devices(token: &Value, all: &Value) -> String {
    let Some(ids) = token["devices"].as_array() else {
        return "all".into();
    };
    let all = all.as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |id: &Value| {
        let found = all.iter().find(|device| device["id"] == *id);
        let name = found.and_then(|device| device["name"].as_str());
        name.unwrap_or("(deleted)").to_string()
    };
    ids.iter().map(name).collect::<Vec<String>>().join(", ")
}

fn tokens(list: &Value, all: &Value) -> String {
    let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
    if list.is_empty() {
        return "no tokens: `luzctl access add <name>` makes one".into();
    }
    let rows: Vec<Vec<String>> = list
        .iter()
        .map(|token| {
            vec![
                token["name"].as_str().unwrap_or("-").into(),
                token["rights"]
                    .as_str()
                    .unwrap_or("unknown, gets nobody in")
                    .into(),
                devices(token, all),
                ago(&token["created_at_ms"]),
                ago(&token["last_used_at_ms"]),
                token["connections"].to_string(),
            ]
        })
        .collect();
    table(
        &[
            "TOKEN",
            "RIGHTS",
            "DEVICES",
            "MADE",
            "LAST USED",
            "CONNECTIONS",
        ],
        &rows,
    )
}
