// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `streams …`: a stream belongs to the connection that started it (ADR 0023), so `streams start` stays connected
//! and reports the stream's states until it ends; closing it (Ctrl-C) ends the stream.

use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, failure};
use crate::args::Command;
use crate::render_streams;

/// How long to wait for an event before asking the service whether the stream still exists.
const POLL: Duration = Duration::from_secs(2);

pub fn run(client: &Client, command: &Command, json: bool) -> Result<Done, RpcError> {
    match command {
        Command::StreamsList => {
            let list = client.call("stream.list", None)?;
            let text = render_streams::list(&list);
            Ok(Done::new(list, text))
        }
        Command::StreamsStop { stream } => {
            let result = client.call("stream.stop", Some(json!({ "stream": stream })))?;
            Ok(Done::new(result, format!("stopping {stream}")))
        }
        Command::StreamsStart {
            device,
            url,
            token,
            fps,
            bitrate_kbps,
            codec,
            sound,
        } => {
            let mut params = json!({ "device": device, "url": url });
            for (name, value) in [("fps", fps), ("bitrate_kbps", bitrate_kbps)] {
                if let Some(value) = value {
                    params[name] = json!(value);
                }
            }
            if let Some(codec) = codec.as_deref().filter(|codec| *codec != "h264") {
                params["codec"] = json!(codec); // a service before 1.9 refuses it, and only then
            }
            if *sound {
                params["sound"] = json!(true); // as with the codec
            }
            if let Some(token) = token {
                params["token"] = json!(token);
            }
            follow(client, client.call("stream.start", Some(params))?, json)
        }
        _ => Ok(Done::new(Value::Null, String::new())),
    }
}

/// Prints each new state of `stream` until it ends: success when it was stopped, an error otherwise.
fn follow(client: &Client, stream: Value, json: bool) -> Result<Done, RpcError> {
    let id = stream["id"].clone();
    show(&stream, json, true);
    let told = |stream: &Value| (stream["state"].clone(), stream["sound_error"].clone());
    let mut last = told(&stream);
    loop {
        match client.next_event(POLL) {
            Some((event, update)) if event == "stream.state" && update["id"] == id => {
                if told(&update) == last {
                    continue; // the answer of `stream.start` and its first event say the same
                }
                last = told(&update);
                if update["state"] == "ended" {
                    return ended(&update, json);
                }
                show(&update, json, true);
            }
            Some(_) => {}
            None => {
                // No event in a while: the service still has to know the stream.
                let list = client.call("stream.list", None)?;
                let known = list["streams"]
                    .as_array()
                    .is_some_and(|streams| streams.iter().any(|known| known["id"] == id));
                if !known {
                    return Err(failure("stream", "the stream is gone"));
                }
            }
        }
    }
}

/// The last state: a stop is a success; a device that stopped, a server that refused or an encoder that failed is not.
fn ended(stream: &Value, json: bool) -> Result<Done, RpcError> {
    let reason = stream["reason"].as_str().unwrap_or("error");
    let failed = !matches!(reason, "stopped" | "client_gone");
    show(stream, json, !failed);
    if !failed {
        return Ok(Done::shown());
    }
    let error = stream["error"].as_str();
    Err(match reason {
        "device_stopped" => failure("vm_state", "the device stopped"),
        _ => failure("stream", error.unwrap_or("the stream failed")),
    })
}

/// A state of the stream: a line, or its `StreamInfo` as JSON; `text` false keeps a failure's line off stdout
/// (the error on stderr says it).
fn show(stream: &Value, json: bool, text: bool) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(stream).unwrap_or_default()
        );
    } else if text {
        println!("{}", render_streams::line(stream));
    }
}
