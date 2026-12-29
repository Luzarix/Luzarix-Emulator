// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `access …` of the command line (ADR 0031, ADR 0044). A token is only ever printed, never taken as an argument.

use serde_json::{Value, json};

use crate::args::{Command, Words};

const ON: &str = "access on <address:port> [--page https://…]… [--host NAME]… [--stream-host HOST]… [--tls] \
                  [--certificate FILE --key FILE]";
const ADD: &str = "access add <name> [--rights view|control|manage] [--device DEVICE]…";

/// What to do with the tokens of clients over the network.
#[derive(Debug, Clone, PartialEq)]
pub enum AccessCommand {
    List,
    Add {
        name: String,
        /// `None`: asked for in the terminal.
        rights: Option<String>,
        /// Ids or names; empty: every device.
        devices: Vec<String>,
    },
    Remove {
        name: String,
    },
    /// `on <address:port>` with what goes with it, or `off`: the params of `access.set_network`.
    Network(Value),
}

pub fn access(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = rest
        .split_first()
        .ok_or("usage: luzctl access list|add|remove|on|off")?;
    let mut words = Words::split(rest)?;
    let command = match verb.as_str() {
        "list" => words
            .finish(0, "access list")
            .map(|_| AccessCommand::List)?,
        "add" => {
            let rights = words.value("--rights");
            if let Some(level) = &rights
                && !["view", "control", "manage"].contains(&level.as_str())
            {
                return Err(format!("no level `{level}` (usage: luzctl {ADD})"));
            }
            AccessCommand::Add {
                rights,
                devices: words.values("--device"),
                name: words.finish(1, ADD)?.remove(0),
            }
        }
        "remove" => AccessCommand::Remove {
            name: words.finish(1, "access remove <name>")?.remove(0),
        },
        "on" => AccessCommand::Network(on(words)?),
        "off" => words
            .finish(0, "access off")
            .map(|_| AccessCommand::Network(json!({ "listen": null })))?,
        other => return Err(format!("unknown access command `{other}`")),
    };
    Ok(Command::Access(command))
}

fn on(mut words: Words) -> Result<Value, String> {
    let mut choice = json!({ "origins": words.values("--page"), "hosts": words.values("--host"),
        "stream_hosts": words.values("--stream-host") });
    if words.flag("--tls") {
        choice["tls"] = json!(true);
    }
    for name in ["certificate", "key"] {
        if let Some(file) = words.value(&format!("--{name}")) {
            // The service runs in another folder.
            let file = std::path::absolute(&file).map_err(|error| format!("{file}: {error}"))?;
            choice[name] = json!(file);
        }
    }
    choice["listen"] = json!(words.finish(1, ON)?.remove(0));
    Ok(choice)
}
