// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Downloads from the releases (ADR 0028): `catalog`, `images pull`, `runtime list|pull`, `pull cancel`. A pull belongs
//! to the connection that started it: closing the command (Ctrl-C) stops it, the next pull goes on from there.

use std::io::{IsTerminal, Write};
use std::time::Duration;

use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::Done;
use crate::args_pull::PullCommand;
use crate::render::fields;
use crate::render_library as render;

/// Gigabytes over a slow connection: the service ends a pull that stands still by itself.
const PULL_LIMIT: Duration = Duration::from_secs(24 * 60 * 60);
/// Percent between two lines of one stage when the output is not a terminal.
const STEP: u64 = 10;

pub fn run(client: &Client, command: &PullCommand) -> Result<Done, RpcError> {
    let of_version = |mut params: Value, version: &Option<String>| {
        if let Some(version) = version {
            params["version"] = json!(version);
        }
        params
    };
    match command {
        PullCommand::Catalog { refresh } => {
            let params = Some(json!({ "refresh": refresh }));
            let catalog = client.call("catalog.list", params)?;
            Ok(Done::new(catalog.clone(), render::catalog(&catalog)))
        }
        PullCommand::Image { image, version } => {
            let params = of_version(json!({ "image": image }), version);
            pull(client, "images.pull", params)
        }
        PullCommand::RuntimeList => {
            let list = client.call("runtime.list", None)?;
            Ok(Done::new(list.clone(), render::runtimes(&list)))
        }
        PullCommand::Runtime { version } => {
            pull(client, "runtime.pull", of_version(json!({}), version))
        }
        PullCommand::Cancel { item } => {
            let result = client.call("pull.cancel", Some(json!({ "item": item })))?;
            Ok(Done::new(result, format!("cancelled {item}")))
        }
    }
}

fn pull(client: &Client, method: &str, params: Value) -> Result<Done, RpcError> {
    let installed = watched(client, method, params, "pull.progress", PULL_LIMIT)?;
    Ok(Done::new(installed.clone(), fields(&installed)))
}

/// Runs a long call; the progress in its events `progress` goes to stderr, so stdout has the result only.
pub fn watched(
    client: &Client,
    method: &str,
    params: Value,
    progress: &str,
    limit: Duration,
) -> Result<Value, RpcError> {
    let mut lines = ProgressLines::new(std::io::stderr().is_terminal());
    let path = params["path"].clone();
    let result = client.call_watched(method, Some(params), limit, &mut |event, payload| {
        // Layers of other clients are built too, and the events of a build name its folder.
        if event == progress
            && payload["path"] == path
            && let Some(text) = lines.next(payload)
        {
            write!(std::io::stderr(), "{text}").ok();
        }
    });
    if let Some(end) = lines.end() {
        write!(std::io::stderr(), "{end}").ok();
    }
    result
}

/// What to write for each progress event: one line rewritten in a terminal, else a line per stage and `STEP` percent.
struct ProgressLines {
    terminal: bool,
    /// The last line written: its item, stage and step.
    last: Option<(String, String, u64)>,
}

impl ProgressLines {
    fn new(terminal: bool) -> ProgressLines {
        ProgressLines {
            terminal,
            last: None,
        }
    }

    fn next(&mut self, event: &Value) -> Option<String> {
        let of = |member: &str| event[member].as_str().unwrap_or_default().to_string();
        let step = event["percent"].as_u64().unwrap_or(0) / STEP;
        let current = (of("item"), of("stage"), step);
        let repeated = self.last.as_ref() == Some(&current);
        self.last = Some(current);
        let line = render::progress(event);
        if self.terminal {
            return Some(format!("\r{line:<48}"));
        }
        (!repeated).then(|| format!("{line}\n"))
    }

    /// Ends the rewritten line before anything else is printed.
    fn end(&self) -> Option<&'static str> {
        (self.terminal && self.last.is_some()).then_some("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(stage: &str, percent: u64) -> Value {
        json!({ "item": "a@1", "stage": stage, "percent": percent, "bytes": percent, "total": 100 })
    }

    #[test]
    fn a_line_per_stage_and_step_without_a_terminal() {
        let mut lines = ProgressLines::new(false);
        let mut written = 0;
        for percent in 0..=100 {
            written += usize::from(lines.next(&event("download", percent)).is_some());
        }
        assert_eq!(written, 11);
        assert!(lines.next(&event("unpack", 100)).is_some());
        assert_eq!(lines.end(), None);
    }

    #[test]
    fn one_rewritten_line_in_a_terminal() {
        let mut lines = ProgressLines::new(true);
        assert_eq!(lines.end(), None);
        let first = lines.next(&event("download", 1)).unwrap();
        let second = lines.next(&event("download", 1)).unwrap();
        assert!(first.starts_with('\r') && first == second && !first.contains('\n'));
        assert_eq!(lines.end(), Some("\n"));
    }
}
