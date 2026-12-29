// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `snapshot …` and `devices suspend` (ADR 0040).

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, LONG_CALL, device_done};
use crate::args_snapshots::{SnapshotCommand, Target, Verb};
use crate::render::{table, text};

pub fn run(client: &Client, command: &SnapshotCommand) -> Result<Done, RpcError> {
    let long =
        |method: &str, params: Value| client.call_with_timeout(method, Some(params), LONG_CALL);
    match command {
        SnapshotCommand::List { device } => {
            let list = client.call("snapshots.list", Some(json!({ "device": device })))?;
            Ok(Done::new(list.clone(), shown(&list)))
        }
        SnapshotCommand::Suspend { device, force } => {
            let params = json!({ "device": device, "force": force });
            Ok(device_done(long("devices.suspend", params)?))
        }
        SnapshotCommand::Change { verb, target } => {
            let Target {
                device,
                name,
                force,
            } = target;
            let params = json!({ "device": device, "name": name, "force": force });
            match verb {
                Verb::Load => Ok(device_done(long("snapshots.load", params)?)),
                Verb::Save => {
                    let saved = long("snapshots.save", params)?;
                    let what = format!("saved {}", line(&saved).join("  "));
                    Ok(Done::new(saved, what))
                }
                Verb::Delete => {
                    let result = client.call("snapshots.delete", Some(params))?;
                    Ok(Done::new(result, format!("deleted {name}")))
                }
            }
        }
    }
}

fn shown(list: &Value) -> String {
    let snapshots = list["snapshots"].as_array().cloned().unwrap_or_default();
    let rows: Vec<Vec<String>> = snapshots.iter().map(line).collect();
    table(&["NAME", "SAVED", "SIZE", "STARTS"], &rows)
}

fn line(snapshot: &Value) -> Vec<String> {
    let starts = match (snapshot["problem"].as_str(), &snapshot["memory"]) {
        (Some(problem), _) => format!("not usable: {problem}"),
        (None, Value::Bool(true)) => "where it was".into(),
        _ => "with a boot".into(),
    };
    let mib = snapshot["size_bytes"].as_u64().unwrap_or(0) >> 20;
    vec![
        text(&snapshot["name"]),
        text(&snapshot["created_at"]),
        format!("{mib} MiB"),
        starts,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_tells_how_each_one_starts() {
        let list = json!({ "snapshots": [
            { "name": "clean", "created_at": "2026-12-24T10:00:00Z", "size_bytes": 734_003_200, "memory": true },
            { "name": "off", "created_at": "2026-12-24T11:00:00Z", "size_bytes": 1_048_576, "memory": false },
            { "name": "old", "created_at": "", "size_bytes": 0, "memory": false, "problem": "it has format 9" },
        ]});
        let shown = shown(&list);
        let lines: Vec<&str> = shown.lines().collect();
        assert!(lines[1].ends_with("700 MiB  where it was"), "{shown}");
        assert!(lines[2].ends_with("with a boot"), "{shown}");
        assert!(lines[3].ends_with("not usable: it has format 9"), "{shown}");
    }
}
