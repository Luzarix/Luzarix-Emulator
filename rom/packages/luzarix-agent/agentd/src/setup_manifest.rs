// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `setup/setup.json` of a layer (`luz_setup` 1.0, ADR 0033), read and checked. The host wrote it from a recipe it checked;
//! which names may be set, and that a file stays inside the layer, is checked again here.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::log;

const MANIFEST_LIMIT: u64 = 4 * 1024 * 1024;
const PROPERTIES: [&str; 5] = ["persist.", "debug.", "log.tag.", "dalvik.vm.", "ro.config."];
const NAMESPACES: [&str; 3] = ["system", "secure", "global"];
const TIMEOUT_LIMIT_S: u64 = 600;

#[derive(Debug, PartialEq)]
pub struct Script {
    pub name: String,
    pub file: PathBuf,
    pub first_start: bool,
    pub timeout: Duration,
}

#[derive(Debug, PartialEq)]
pub struct App {
    pub package: String,
    pub files: Vec<PathBuf>,
}

/// One layer's `setup.json`.
#[derive(Debug, PartialEq)]
pub struct Setup {
    pub build: String,
    pub name: String,
    pub properties: Vec<(String, String)>,
    /// Namespace, key, value.
    pub settings: Vec<(String, String, String)>,
    pub apps: Vec<App>,
    pub scripts: Vec<Script>,
}

fn name(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && value.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn plain(value: &str) -> bool {
    value.len() <= 256 && !value.chars().any(char::is_control)
}

/// `apps/0/base.apk` in the folder `setup`; nothing that leaves it.
fn inside(folder: &Path, value: &Value) -> Result<PathBuf, String> {
    let path = Path::new(value.as_str().unwrap_or_default());
    let stays = path.components().all(|part| matches!(part, Component::Normal(_)));
    if path.as_os_str().is_empty() || !stays {
        return Err(format!("{value} is not a file of the layer"));
    }
    Ok(folder.join(path))
}

fn list<'a>(value: &'a Value, member: &str) -> impl Iterator<Item = &'a Value> {
    value[member].as_array().into_iter().flatten()
}

fn members(value: &Value) -> impl Iterator<Item = (&str, &str)> {
    value.as_object().into_iter().flatten().filter_map(|(key, value)| Some((key.as_str(), value.as_str()?)))
}

/// Reads `setup.json` of the folder `setup`; an entry that may not be set is left out and logged.
pub fn parse(text: &str, folder: &Path) -> Result<Setup, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let version = value["luz_setup"].as_str().unwrap_or_default();
    if !version.starts_with("1.") {
        return Err(format!("luz_setup {version:?} is not known to this image"));
    }
    let build = value["build"].as_str().unwrap_or_default().to_owned();
    if build.len() != 32 || !build.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("no build number".into());
    }
    let mut setup = Setup {
        build,
        name: value["name"].as_str().filter(|n| plain(n)).unwrap_or("a layer").to_owned(),
        properties: Vec::new(),
        settings: Vec::new(),
        apps: Vec::new(),
        scripts: Vec::new(),
    };
    for (key, text) in members(&value["properties"]) {
        if PROPERTIES.iter().any(|group| key.starts_with(group)) && name(key) && plain(text) {
            setup.properties.push((key.into(), text.into()));
        } else {
            log(&format!("setup: the property {key:?} is not one a layer sets"));
        }
    }
    for namespace in NAMESPACES {
        for (key, text) in members(&value["settings"][namespace]) {
            if name(key) && plain(text) {
                setup.settings.push((namespace.into(), key.into(), text.into()));
            }
        }
    }
    for app in list(&value, "apps") {
        let files: Result<Vec<PathBuf>, String> = list(app, "files").map(|file| inside(folder, file)).collect();
        let package = app["package"].as_str().unwrap_or_default().to_owned();
        setup.apps.push(App { package, files: files? });
    }
    for script in list(&value, "scripts") {
        setup.scripts.push(Script {
            name: script["name"].as_str().filter(|n| plain(n)).unwrap_or("a script").to_owned(),
            file: inside(folder, &script["file"])?,
            first_start: script["run"] == "first_start",
            timeout: Duration::from_secs(script["timeout_s"].as_u64().unwrap_or(60).clamp(1, TIMEOUT_LIMIT_S)),
        });
    }
    Ok(setup)
}

/// The setups of the layers mounted at `roots`, the lowest first. A layer without one is not an error.
pub fn read(roots: &[PathBuf]) -> Vec<Setup> {
    let read = |root: &PathBuf| {
        let folder = root.join("setup");
        let mut text = String::new();
        File::open(folder.join("setup.json")).ok()?.take(MANIFEST_LIMIT).read_to_string(&mut text).ok()?;
        parse(&text, &folder).inspect_err(|error| log(&format!("setup: {}: {error}", root.display()))).ok()
    };
    roots.iter().filter_map(read).collect()
}
