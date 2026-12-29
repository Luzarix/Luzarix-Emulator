// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a device applies by itself: `setup/setup.json` of the layer (`luz_setup` 1.0) with the APK files and scripts
//! beside it. The agent in the device reads it (`rom/packages/luzarix-agent`, `setup.rs`).

use serde::Serialize;

use super::check::Plan;
use super::format::{Install, Run, Settings};
use super::{Source, check};

/// The folder in the layer, beside `product` and `system_ext`.
pub const FOLDER: &str = "setup";
pub const MANIFEST: &str = "setup.json";
const TIMEOUT_S: u16 = 60;

#[derive(Debug, Serialize)]
pub struct Setup<'a> {
    luz_setup: &'static str,
    /// Another one for every build: a device does once per build what is done once.
    build: &'a str,
    name: &'a str,
    properties: &'a std::collections::BTreeMap<String, String>,
    settings: Settings,
    apps: Vec<SetupApp<'a>>,
    scripts: Vec<SetupScript<'a>>,
}

#[derive(Debug, Serialize)]
struct SetupApp<'a> {
    package: &'a str,
    /// Paths in the folder `setup`, the base first.
    files: Vec<String>,
}

#[derive(Debug, Serialize)]
struct SetupScript<'a> {
    /// The path in the recipe, for the log.
    name: &'a str,
    file: String,
    run: Run,
    timeout_s: u16,
}

/// The place of the file `number` of the app `index` in the folder `setup`.
pub fn app_file(index: usize, number: usize) -> String {
    if number == 0 {
        format!("apps/{index}/base.apk")
    } else {
        format!("apps/{index}/split_{number}.apk")
    }
}

pub fn script_file(index: usize) -> String {
    format!("scripts/{index}.sh")
}

/// `None`: the layer has nothing for the device to do.
pub fn of<'a>(source: &'a Source, plan: &'a Plan, build: &'a str) -> Option<Setup<'a>> {
    if check::setup_members(source).is_empty() {
        return None;
    }
    let user = plan.apps.iter().filter(|app| app.install == Install::User);
    Some(Setup {
        luz_setup: "1.0",
        build,
        name: &source.recipe.name,
        properties: &source.recipe.properties,
        settings: source.recipe.settings.clone().unwrap_or_default(),
        apps: user
            .enumerate()
            .map(|(index, app)| SetupApp {
                package: &app.package,
                files: (0..app.files.len()).map(|n| app_file(index, n)).collect(),
            })
            .collect(),
        scripts: plan
            .scripts
            .iter()
            .enumerate()
            .map(|(index, (entry, _))| SetupScript {
                name: &entry.file,
                file: script_file(index),
                run: entry.run,
                timeout_s: entry.timeout_s.unwrap_or(TIMEOUT_S),
            })
            .collect(),
    })
}
