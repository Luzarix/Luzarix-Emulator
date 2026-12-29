// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `proxies …`: the list of proxies the devices use (ADR 0049), and `--proxy` of the commands that make or change a
//! device. What was typed is not repeated in a message: a whole address holds a password.

use std::io::{BufRead, IsTerminal, Read, Write};
use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, failure};
use crate::args_proxies::{ProxyCommand, STDIN};
use crate::render_proxies as render;

/// A check waits for others to end; a rotation also for the provider.
const CHECK_LIMIT: Duration = Duration::from_secs(5 * 60);
/// As many as the service checks at once.
const AT_ONCE: usize = 8;

pub fn run(client: &Client, command: &ProxyCommand) -> Result<Done, RpcError> {
    let one = |info: Value| Done::new(info.clone(), render::proxy(&info));
    match command {
        ProxyCommand::List => {
            let list = client.call("proxies.list", None)?;
            let text = render::proxies(&list);
            Ok(Done::new(list, text))
        }
        ProxyCommand::Add(params) => {
            let params = with_address(params.clone())?;
            Ok(one(client.call("proxies.add", Some(params))?))
        }
        ProxyCommand::Import { file, kind } => {
            let mut params = json!({ "text": lines(file)? });
            if let Some(kind) = kind {
                params["kind"] = json!(kind);
            }
            let done = client.call("proxies.import", Some(params))?;
            let text = render::imported(&done);
            Ok(Done::new(done, text))
        }
        ProxyCommand::Update { proxy, changes } => {
            let mut params = with_address(changes.clone())?;
            params["proxy"] = json!(find(client, proxy)?);
            Ok(one(client.call("proxies.update", Some(params))?))
        }
        ProxyCommand::Delete { proxy, detach } => {
            let mut params = json!({ "proxy": find(client, proxy)? });
            if *detach {
                params["detach"] = json!(true);
            }
            let result = client.call("proxies.delete", Some(params))?;
            Ok(Done::new(result, "deleted".into()))
        }
        ProxyCommand::Check { proxy, service } => {
            let params = if proxy == STDIN || proxy.contains("://") {
                with_address(json!({ "url": proxy }))?
            } else {
                json!({ "proxy": find(client, proxy)? })
            };
            let params = asking(params, service.as_ref());
            let found = client.call_with_timeout("proxies.check", Some(params), CHECK_LIMIT)?;
            Ok(checked(found))
        }
        ProxyCommand::CheckAll { service } => check_all(client, service.as_ref()),
        ProxyCommand::Rotate { proxy, service } => {
            let params = asking(json!({ "proxy": find(client, proxy)? }), service.as_ref());
            let found = client.call_with_timeout("proxies.rotate", Some(params), CHECK_LIMIT)?;
            Ok(checked(found))
        }
    }
}

/// `params` with the service that is to tell the exit address.
fn asking(mut params: Value, service: Option<&String>) -> Value {
    if let Some(service) = service {
        params["service"] = json!(service);
    }
    params
}

/// The result of a check; a proxy that does not work gives the command the exit code of an error.
fn checked(found: Value) -> Done {
    let works = found["ok"] == true;
    let text = render::check(&found);
    let done = Done::new(found, text);
    if works { done } else { done.failed() }
}

/// Checks every proxy of the list, and shows the list with what was found.
fn check_all(client: &Client, service: Option<&String>) -> Result<Done, RpcError> {
    let list = client.call("proxies.list", None)?;
    let proxies = list["proxies"].as_array().cloned().unwrap_or_default();
    let params: Vec<Value> = proxies
        .iter()
        // One whose password cannot be read says so in the list.
        .filter(|proxy| proxy["problem"].is_null())
        .map(|proxy| asking(json!({ "proxy": proxy["id"] }), service))
        .collect();
    let terminal = std::io::stderr().is_terminal();
    let mut done = 0;
    let mut refused = None;
    client.call_each(
        "proxies.check",
        &params,
        (AT_ONCE, CHECK_LIMIT),
        &mut |_, result| {
            done += 1;
            if terminal {
                write!(std::io::stderr(), "\rchecked {done} of {}", params.len()).ok();
            }
            match result {
                // Deleted while the others were checked: it is no longer in the list either.
                Err(error) if error.kind != "not_found" => refused = Some(error),
                _ => {}
            }
        },
    );
    if terminal && done > 0 {
        writeln!(std::io::stderr()).ok();
    }
    if let Some(error) = refused {
        return Err(error);
    }
    let list = client.call("proxies.list", None)?;
    let works = |proxy: &Value| proxy["last_check"]["ok"] == true;
    let all = list["proxies"]
        .as_array()
        .is_none_or(|p| p.iter().all(works));
    let text = render::proxies(&list);
    let done = Done::new(list, text);
    Ok(if all { done } else { done.failed() })
}

/// The id of the proxy of the list that `given` names: by its id, its name (ignoring case) or its `host:port`.
fn find(client: &Client, given: &str) -> Result<String, RpcError> {
    let list = client.call("proxies.list", None)?;
    let all = list["proxies"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let id = |proxy: &Value| proxy["id"].as_str().unwrap_or_default().to_string();
    let named = |proxy: &&Value| {
        let name = proxy["name"].as_str().map(str::to_lowercase);
        name == Some(given.to_lowercase()) || render::place(proxy) == given
    };
    if let Some(proxy) = all.iter().find(|proxy| id(proxy) == given) {
        return Ok(id(proxy));
    }
    let found: Vec<String> = all.iter().filter(named).map(id).collect();
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(failure(
            "not_found",
            "no such proxy in the list: name one by its id, its name or its host:port (`luzctl proxies`)",
        )),
        several => Err(failure(
            "conflict",
            &format!(
                "several proxies have this name: take the id of one of them: {}",
                several.join(", ")
            ),
        )),
    }
}

/// Gives the `network` of a device's configuration the proxy `given`: an address of its own, or one of the list; `none`
/// takes the proxy away.
pub(crate) fn choose(client: &Client, config: &mut Value, given: &str) -> Result<(), RpcError> {
    let own = given == STDIN || given.contains("://");
    let (member, value) = match given {
        "none" => ("", Value::Null),
        _ if own => (
            "proxy",
            with_address(json!({ "url": given }))?["url"].take(),
        ),
        _ => ("proxy_id", json!(find(client, given)?)),
    };
    if let Some(network) = config["network"].as_object_mut() {
        network.remove("proxy");
        network.remove("proxy_id");
    } else if !member.is_empty() {
        config["network"] = json!({ "mode": "wifi" });
    }
    if !member.is_empty() {
        config["network"][member] = value;
    }
    if member == "proxy_id" && is_older_than_1_4(config) {
        config["luz_config"] = json!("1.4");
    }
    Ok(())
}

fn is_older_than_1_4(config: &Value) -> bool {
    let version = config["luz_config"].as_str().unwrap_or_default();
    let minor = version
        .strip_prefix("1.")
        .and_then(|m| m.parse::<u32>().ok());
    minor.is_some_and(|minor| minor < 4)
}

/// `params` with the address from stdin when its `url` says so.
fn with_address(mut params: Value) -> Result<Value, RpcError> {
    if params["url"] == STDIN {
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line);
        read.map_err(|error| unreadable(&error))?;
        params["url"] = json!(line.trim());
    }
    Ok(params)
}

/// The lines of a file, or of stdin.
fn lines(file: &str) -> Result<String, RpcError> {
    let mut bytes = Vec::new();
    let read = if file == STDIN {
        std::io::stdin().lock().read_to_end(&mut bytes)
    } else {
        std::fs::File::open(file).and_then(|mut file| file.read_to_end(&mut bytes))
    };
    read.map_err(|error| unreadable(&error))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| failure("invalid_params", "the proxies are not text in UTF-8"))?;
    // Notepad puts a mark before the first line.
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

fn unreadable(error: &std::io::Error) -> RpcError {
    failure(
        "invalid_params",
        &format!("cannot read the proxies: {error}"),
    )
}
