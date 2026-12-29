// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Checks a recipe against its files and the image: [`Plan`] is what a build would make, or why it cannot.

use std::path::PathBuf;

use super::app_entries::{APPS_MAX, apps};
use super::files::Files;
use super::format::{Install, ScriptEntry, VERSION};
use super::{Facts, Note, Source, file_size, paths, rules};

/// Together the files of a recipe are at most this large.
pub(super) const TOTAL_MAX: u64 = 3 << 30;
pub(super) const FILE_MAX: u64 = 2 << 30;
const SCRIPT_MAX: u64 = 1 << 20;
const TIMEOUT_MAX: u16 = 600;
const NAME_MAX: usize = 64;
const SCRIPTS_MAX: usize = 32;
/// Enough to work with; a broken folder of thousands of files does not need a line for each.
const NOTES_MAX: usize = 100;

/// An app of the recipe with its APK files, the base first.
#[derive(Debug, Clone)]
pub struct App {
    pub package: String,
    pub version_name: String,
    pub install: Install,
    pub(super) files: Vec<PathBuf>,
}

/// What a recipe makes. It can be built when there are no `problems`.
#[derive(Debug, Default)]
pub struct Plan {
    pub problems: Vec<Note>,
    pub warnings: Vec<Note>,
    pub apps: Vec<App>,
    pub(super) files: Files,
    /// Folders of apps the device does not have, as `product/app/Calendar`.
    pub removed: Vec<String>,
    /// The scripts with their files, in the order they run.
    pub(super) scripts: Vec<(ScriptEntry, PathBuf)>,
    /// The size of all files the recipe names.
    pub size_bytes: u64,
}

impl Plan {
    pub fn file_count(&self) -> usize {
        self.files.found.len()
    }

    /// The scripts as the recipe names them: a person reads them before using somebody else's recipe.
    pub fn script_names(&self) -> Vec<String> {
        self.scripts.iter().map(|(s, _)| s.file.clone()).collect()
    }

    pub(super) fn refuse(&mut self, note: Note) {
        if self.problems.len() < NOTES_MAX {
            self.problems.push(note);
        }
    }

    /// Counts the size of a file; refuses what is over the bound.
    pub(super) fn add_size(&mut self, source: &Source, member: &str, size: u64) {
        let before = self.size_bytes;
        self.size_bytes = before.saturating_add(size);
        if before <= TOTAL_MAX && self.size_bytes > TOTAL_MAX {
            self.refuse(source.note(member, "with this file the recipe is larger than 3 GiB"));
        }
    }
}

pub(super) fn plan(source: &Source, facts: &Facts) -> Plan {
    let mut plan = Plan::default();
    head(source, facts, &mut plan);
    apps(source, facts, &mut plan);
    Files::collect(source, facts, &mut plan);
    removed(source, facts, &mut plan);
    values(source, &mut plan);
    scripts(source, &mut plan);
    if facts.applies_setup == Some(false) {
        for member in setup_members(source) {
            let text =
                "the image is older than this and cannot apply it: its devices refuse the layer";
            plan.warnings.push(source.note(member, text));
        }
    }
    plan.problems.sort_by_key(|note| note.line);
    plan.warnings.sort_by_key(|note| note.line);
    plan
}

/// The members a device applies by itself.
pub(super) fn setup_members(source: &Source) -> Vec<&'static str> {
    let recipe = &source.recipe;
    let user_app = recipe.apps.iter().any(|app| app.install == Install::User);
    let settings = recipe.settings.as_ref();
    let has_settings =
        settings.is_some_and(|s| s.tables().iter().any(|(_, table)| !table.is_empty()));
    [
        ("properties", !recipe.properties.is_empty()),
        ("settings", has_settings),
        ("scripts", !recipe.scripts.is_empty()),
        ("apps", user_app),
    ]
    .into_iter()
    .filter_map(|(member, used)| used.then_some(member))
    .collect()
}

fn head(source: &Source, facts: &Facts, plan: &mut Plan) {
    let recipe = &source.recipe;
    if recipe.luz_recipe != VERSION {
        let text = format!("this service reads luz_recipe {VERSION}");
        plan.refuse(source.note("luz_recipe", text));
    }
    let length = recipe.name.chars().count();
    if length == 0 || length > NAME_MAX || recipe.name.chars().any(char::is_control) {
        plan.refuse(source.note("name", format!("a name has 1 to {NAME_MAX} characters")));
    }
    if let Some(image) = &facts.missing {
        plan.refuse(source.note("image", format!("no image `{image}` is installed")));
    }
    if facts.mounts_layers == Some(false) {
        plan.refuse(source.note("image", "devices of this image cannot have layers"));
    }
    for (member, line) in &source.lines.repeated {
        plan.refuse(Note {
            line: *line,
            ..source.note(member, "the name is there twice")
        });
    }
    let empty = recipe.apps.is_empty() && recipe.files.is_empty() && recipe.remove.is_empty();
    if empty && setup_members(source).is_empty() {
        plan.refuse(source.note("luz_recipe", "the recipe has nothing for a device"));
    }
    for (member, count, max) in [
        ("apps", recipe.apps.len(), APPS_MAX),
        ("scripts", recipe.scripts.len(), SCRIPTS_MAX),
    ] {
        if count > max {
            plan.refuse(source.note(member, format!("at most {max} entries")));
        }
    }
}

fn removed(source: &Source, facts: &Facts, plan: &mut Plan) {
    let entries = &source.recipe.remove;
    if entries.is_empty() {
        return;
    }
    let folders = match &facts.app_folders {
        Some(Ok(folders)) => folders,
        Some(Err(reason)) => {
            plan.refuse(source.note("remove", format!("the image cannot be read: {reason}")));
            return;
        }
        None if facts.missing.is_some() => return,
        None => {
            plan.refuse(source.note(
                "remove",
                "name the image in `image`: its apps are looked up",
            ));
            return;
        }
    };
    for (index, path) in entries.iter().enumerate() {
        let member = format!("remove[{index}]");
        let found = paths::app_folder(path).and_then(|folder| {
            rules::removable(&folder)?;
            if !folders.contains(&folder) {
                let kind = folder.rsplit_once('/').map_or("", |(kind, _)| kind);
                let there: Vec<&str> = folders
                    .iter()
                    .filter_map(|f| f.strip_prefix(kind)?.strip_prefix('/'))
                    .collect();
                let there = there.join(", ");
                return Err(format!(
                    "the image has no `{path}`; in /{kind} it has {there}"
                ));
            }
            Ok(folder)
        });
        match found {
            Ok(folder) if plan.removed.contains(&folder) => {
                plan.refuse(source.note(&member, "the folder is there twice"));
            }
            Ok(folder) => plan.removed.push(folder),
            Err(reason) => plan.refuse(source.note(&member, reason)),
        }
    }
}

fn values(source: &Source, plan: &mut Plan) {
    for (name, value) in &source.recipe.properties {
        if let Err(reason) = rules::property(name, value) {
            plan.refuse(source.note(&format!("properties.{name}"), reason));
        } else if name.starts_with("ro.") {
            let text = "a device keeps the value of its image when the image sets this too, as `ro.config.ringtone`";
            plan.warnings
                .push(source.note(&format!("properties.{name}"), text));
        }
    }
    for (table, values) in source.recipe.settings.iter().flat_map(|s| s.tables()) {
        for (name, value) in values {
            if let Err(reason) = rules::setting(name, value) {
                plan.refuse(source.note(&format!("settings.{table}.{name}"), reason));
            }
        }
    }
}

fn scripts(source: &Source, plan: &mut Plan) {
    for (index, entry) in source.recipe.scripts.iter().take(SCRIPTS_MAX).enumerate() {
        let member = format!("scripts[{index}].file");
        let read = || {
            let path = paths::source(&source.root, &entry.file)?;
            let size = file_size(&path, SCRIPT_MAX)?;
            let text = std::fs::read(&path).map_err(|e| e.to_string())?;
            if text.is_empty() || text.contains(&0) {
                return Err("not a shell script".to_string());
            }
            Ok((path, size))
        };
        match read() {
            Ok((path, size)) => {
                plan.add_size(source, &member, size);
                plan.scripts.push((entry.clone(), path));
            }
            Err(reason) => plan.refuse(source.note(&member, format!("{}: {reason}", entry.file))),
        }
        if entry.timeout_s.is_some_and(|s| s == 0 || s > TIMEOUT_MAX) {
            let text = format!("1 to {TIMEOUT_MAX} seconds");
            plan.refuse(source.note(&format!("scripts[{index}].timeout_s"), text));
        }
    }
}
