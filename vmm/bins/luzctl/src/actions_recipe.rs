// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `image recipe …` (ADR 0033): the example, the check with the line of every refusal, the build. A build belongs to the
//! connection that started it: closing the command (Ctrl-C) ends it.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use luz_api_client::recipe_example::{self, RECIPE};
use luz_api_client::{Client, RpcError};
use serde_json::{Value, json};

use crate::actions::{Done, failure};
use crate::actions_pull::watched;
use crate::args_recipe::RecipeCommand;
use crate::render::fields;

/// Reading the apps of a large recipe; it may wait for another client's build.
const LIMIT: Duration = Duration::from_secs(60 * 60);
/// `image recipe init`: writes the example, never over a file that is there.
pub fn init(folder: &str) -> Result<Done, RpcError> {
    let folder = absolute(folder)?;
    recipe_example::write(&folder).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => failure("conflict", &error.to_string()),
        _ => failure("resource", &format!("cannot write {error}")),
    })?;
    let shown = folder.display();
    let text = format!(
        "wrote the example recipe to {shown}\ncheck it with: luzctl image recipe check \"{shown}\""
    );
    Ok(Done::new(json!({ "path": folder }), text))
}

pub fn run(client: &Client, command: &RecipeCommand) -> Result<Done, RpcError> {
    match command {
        RecipeCommand::Init { folder } => init(folder),
        RecipeCommand::Check { folder, image } => {
            let params = params(folder, image.as_deref(), None)?;
            let report = client.call_with_timeout("layers.check", Some(params), LIMIT)?;
            let refused = report["problems"].as_array().is_some_and(|p| !p.is_empty());
            let done = Done::new(report.clone(), checked(&report));
            Ok(if refused { done.refused() } else { done })
        }
        RecipeCommand::Build {
            folder,
            image,
            name,
        } => {
            let params = params(folder, image.as_deref(), name.as_deref())?;
            let layer = watched(client, "layers.build", params, "layer.add_progress", LIMIT)
                .map_err(with_lines)?;
            Ok(Done::new(layer.clone(), fields(&layer)))
        }
    }
}

fn params(folder: &str, image: Option<&str>, name: Option<&str>) -> Result<Value, RpcError> {
    let mut params = json!({ "path": absolute(folder)? });
    if let Some(image) = image {
        params["image"] = json!(image);
    }
    if let Some(name) = name {
        params["name"] = json!(name);
    }
    Ok(params)
}

/// The folder for the service, which runs in another one; the path of `recipe.json` itself means its folder.
fn absolute(folder: &str) -> Result<PathBuf, RpcError> {
    let path = std::path::absolute(folder)
        .map_err(|e| failure("invalid_params", &format!("{folder}: {e}")))?;
    match path.parent() {
        Some(parent) if path.ends_with(RECIPE) && !path.is_dir() => Ok(parent.into()),
        _ => Ok(path),
    }
}

/// A refused build names every line of the recipe in its detail.
fn with_lines(mut error: RpcError) -> RpcError {
    let detail = error
        .error
        .as_ref()
        .and_then(|e| e["data"]["detail"].as_str())
        .filter(|detail| detail.starts_with(RECIPE));
    if let Some(detail) = detail {
        error.message = format!("{}:\n{detail}\n", error.message);
    }
    error
}

/// The report of `layers.check`: what is wrong with its line, then what the layer would hold.
fn checked(report: &Value) -> String {
    let list = |member: &str| report[member].as_array().cloned().unwrap_or_default();
    let mut lines: Vec<String> = list("problems").iter().map(|note| line(note, "")).collect();
    lines.extend(list("warnings").iter().map(|note| line(note, "warning: ")));
    let problems = list("problems").len();
    if problems > 0 {
        let noun = if problems == 1 { "problem" } else { "problems" };
        lines.push(format!("{problems} {noun}: the recipe cannot be built"));
        return lines.join("\n");
    }
    let of = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let megabytes = report["size_bytes"].as_f64().unwrap_or(0.0) / 1_000_000.0;
    lines.push(format!("{} can be built", of(&report["name"])));
    for app in list("apps") {
        let install = of(&app["install"]);
        let (package, version) = (of(&app["package"]), of(&app["version_name"]));
        lines.push(format!("  app      {package} {version} ({install})"));
    }
    lines.push(format!("  files    {}", report["files"]));
    for folder in list("removed") {
        lines.push(format!("  removes  {}", of(&folder)));
    }
    for script in list("scripts") {
        let script = of(&script);
        lines.push(format!("  script   {script} (runs as root in the device)"));
    }
    let setup: Vec<String> = list("setup").iter().map(of).collect();
    if !setup.is_empty() {
        let parts = setup.join(", ");
        lines.push(format!(
            "  setup    {parts} (needs an image with `layer_setup`)"
        ));
    }
    lines.push(format!("  size     {megabytes:.1} MB"));
    lines.join("\n")
}

fn line(note: &Value, kind: &str) -> String {
    let member = match note["member"].as_str() {
        None | Some("") => String::new(),
        Some(member) => format!("{member}: "),
    };
    let message = note["message"].as_str().unwrap_or_default();
    format!("{RECIPE}:{}: {kind}{member}{message}", note["line"])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(problems: Value) -> Value {
        json!({ "name": "My image", "problems": problems,
            "warnings": [{ "line": 9, "member": "apps[0].file", "message": "an app of Android" }],
            "apps": [{ "package": "org.example.notes", "version_name": "1.4", "install": "user" }],
            "files": 2, "removed": ["/product/app/Calendar"], "scripts": ["scripts/first-start.sh"],
            "setup": ["scripts", "apps"], "size_bytes": 12_340_000 })
    }

    #[test]
    fn texts() {
        let refused = json!([
            { "line": 5, "member": "files[0].to", "message": "/system/x is not in a partition of a layer" },
            { "line": 1, "member": "", "message": "not JSON" }]);
        let lines = "{\"data\":{\"detail\":\"recipe.json:5: files[0].to: no\"}}";
        let error = RpcError {
            error: serde_json::from_str(lines).ok(),
            ..failure("invalid_params", "the recipe cannot be made a layer")
        };
        let other = failure("invalid_params", "no folder at this absolute path");
        let out = [
            checked(&report(json!([]))),
            checked(&report(refused)),
            with_lines(error).message,
            with_lines(other).message,
        ];
        insta::assert_snapshot!(out.join("\n----\n"));
    }

    #[test]
    fn the_example_goes_where_none_is() {
        let root = std::env::temp_dir().join(format!("luzctl-recipe-{}", std::process::id()));
        let folder = root.join("my image");
        let shown = folder.display().to_string();
        assert!(init(&shown).is_ok());
        assert_eq!(init(&shown).err().unwrap().kind, "conflict");
        let named = absolute(&folder.join(RECIPE).display().to_string()).unwrap();
        assert_eq!(named, folder);
        assert!(absolute("relative").unwrap().is_absolute());
        std::fs::remove_dir_all(&root).ok();
    }
}
