// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `layers.check`, `layers.build` and `layers.build_cancel` (1.9): a layer from a recipe of the user (ADR 0033,
//! `docs/recipe.md`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::common::ImageSelector;

/// Params of `layers.check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecipeParams {
    /// Absolute path of the folder with `recipe.json` on this machine.
    #[schemars(length(min = 1, max = 4096))]
    pub path: String,
    /// The installed image to check against; absent: the one the recipe names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageSelector>,
}

/// Params of `layers.build`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BuildParams {
    /// Absolute path of the folder with `recipe.json` on this machine.
    #[schemars(length(min = 1, max = 4096))]
    pub path: String,
    /// Shown name; absent: the recipe's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64))]
    pub name: Option<String>,
    /// The installed image the layer is for; absent: the one the recipe names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageSelector>,
}

/// Params of `layers.build_cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BuildTarget {
    /// The `path` of the running `layers.build`.
    #[schemars(length(min = 1, max = 4096))]
    pub path: String,
}

/// Result of `layers.check`: what the layer would hold. It can be built when `problems` is empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecipeReport {
    /// The recipe's name; empty when its text cannot be read.
    pub name: String,
    pub problems: Vec<RecipeNote>,
    pub warnings: Vec<RecipeNote>,
    pub apps: Vec<RecipeApp>,
    /// Number of files besides the apps.
    pub files: u32,
    /// Folders of the image's apps the device would not have, as `/product/app/Calendar`.
    pub removed: Vec<String>,
    /// Scripts the device would run as root, as the recipe names them.
    pub scripts: Vec<String>,
    /// What the device would have to apply by itself: the image needs the feature `layer_setup` for it.
    pub setup: Vec<SetupPart>,
    /// Size of all files the recipe names.
    pub size_bytes: u64,
}

/// One refusal or warning about a recipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecipeNote {
    /// The line of `recipe.json`, from 1.
    pub line: u32,
    /// The member it is about, as `files[2].to`; empty: the file as a whole.
    pub member: String,
    /// The reason for people.
    pub message: String,
}

/// An app of a recipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecipeApp {
    pub package: String,
    pub version_name: String,
    pub install: AppInstall,
}

/// How a recipe installs an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppInstall {
    System,
    Privileged,
    /// As if the user had installed it.
    User,
}

/// What a layer made from a recipe does besides adding files (`LayerInfo.recipe`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerRecipe {
    /// Id of the image it was made for, when one was named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Folders of the image's apps its devices do not have, as `/product/app/Calendar`.
    pub removed: Vec<String>,
    /// What its devices apply by themselves; not empty: the image needs the feature `layer_setup`.
    pub setup: Vec<SetupPart>,
}

/// A part of a recipe that the device applies by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SetupPart {
    Properties,
    Settings,
    Scripts,
    /// Apps installed as the user's.
    Apps,
}
