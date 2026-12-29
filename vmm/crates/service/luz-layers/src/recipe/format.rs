// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `recipe.json`, `luz_recipe` 1.0 (`docs/recipe.md`): what a user's own layer is made of.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The version this service reads.
pub const VERSION: &str = "1.0";
/// The recipe's file in its folder.
pub const FILE: &str = "recipe.json";

/// A recipe: apps, files, defaults and scripts that a device gets on top of its image.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    /// Path or URL of `recipe.schema.json`, for editors; the service does not read it.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema_ref: Option<String>,
    /// Format version `1.<minor>`.
    #[schemars(regex(pattern = r"^1\.(0|[1-9][0-9]*)$"))]
    pub luz_recipe: String,
    /// Shown name of the layer.
    #[schemars(length(min = 1, max = 64))]
    pub name: String,
    /// The installed image the recipe is for (`luzctl images list`). Absent: any image of this computer's processor; needed
    /// for `remove`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9._-]{0,63}$"))]
    pub image: Option<String>,
    /// Apps to install.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 200))]
    pub apps: Vec<AppEntry>,
    /// Files and folders for the partitions `product` and `system_ext`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 1000))]
    pub files: Vec<FileEntry>,
    /// Folders of the image's apps the device must not have, as `/product/app/Calendar`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(
        length(max = 200),
        inner(regex(pattern = r"^/(product|system_ext)/(app|priv-app)/[A-Za-z0-9._-]+$"))
    )]
    pub remove: Vec<String>,
    /// Android properties. `persist.*` is set once, the others at every start.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(extend("propertyNames" = { "pattern": r"^(persist|debug|log\.tag|dalvik\.vm|ro\.config)\.[A-Za-z0-9._-]+$" }))]
    pub properties: BTreeMap<String, String>,
    /// Android settings, set once at the device's first start with the layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    /// Shell scripts the device runs as root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 32))]
    pub scripts: Vec<ScriptEntry>,
}

/// One app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AppEntry {
    /// The APK in the recipe's folder.
    pub file: String,
    /// More APK files of the same app (split APKs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 64))]
    pub splits: Vec<String>,
    #[serde(default)]
    pub install: Install,
}

/// How an app is installed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Install {
    /// A part of the system: it cannot be uninstalled.
    #[default]
    System,
    /// A part of the system with the privileged permissions its manifest asks for.
    Privileged,
    /// As if the user had installed it: it can be uninstalled. Installed at the first start.
    User,
}

/// One file or one folder with everything in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    /// The file or folder in the recipe's folder.
    pub from: String,
    /// Where it goes: a path under `/product/` or `/system_ext/`.
    #[schemars(regex(pattern = r"^/(product|system_ext)/.+$"))]
    pub to: String,
    /// Rights of the file, or of every file of the folder; absent: `0644`. Folders are `0755`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = r"^0[0-7]{3}$"))]
    pub mode: Option<String>,
    #[serde(default)]
    pub owner: Owner,
}

/// Owner and group.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Owner {
    #[default]
    #[serde(rename = "root")]
    Root,
    /// For programs the ADB shell runs, as in `/system/bin`.
    #[serde(rename = "root:shell")]
    RootShell,
    #[serde(rename = "system")]
    System,
}

impl Owner {
    /// Android's user and group numbers.
    pub fn ids(self) -> (u16, u16) {
        match self {
            Owner::Root => (0, 0),
            Owner::RootShell => (0, 2000),
            Owner::System => (1000, 1000),
        }
    }
}

/// Values of Android's settings by table, as `settings put <table> <name> <value>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub system: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub secure: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub global: BTreeMap<String, String>,
}

impl Settings {
    /// The tables with their names.
    pub fn tables(&self) -> [(&'static str, &BTreeMap<String, String>); 3] {
        [
            ("system", &self.system),
            ("secure", &self.secure),
            ("global", &self.global),
        ]
    }
}

/// One script for `/system/bin/sh`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptEntry {
    /// The script in the recipe's folder.
    pub file: String,
    #[serde(default)]
    pub run: Run,
    /// The script is ended after this many seconds; absent: 60.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 600))]
    pub timeout_s: Option<u16>,
}

/// When a script runs; always after Android's start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Run {
    /// Once: at the device's first start with the layer.
    #[default]
    FirstStart,
    EveryStart,
}

/// The JSON Schema of a recipe, as `docs/recipe.schema.json` holds it.
pub fn schema_text() -> String {
    let settings = schemars::generate::SchemaSettings::draft2020_12();
    let mut root = settings
        .into_generator()
        .into_root_schema_for::<Recipe>()
        .to_value();
    if let Some(object) = root.as_object_mut() {
        object.insert(
            "$id".into(),
            format!("urn:luzarix:luz-recipe:{VERSION}").into(),
        );
        object.insert("title".into(), format!("luz_recipe {VERSION}").into());
    }
    let mut text = serde_json::to_string_pretty(&root).unwrap_or_default();
    text.push('\n');
    text
}
