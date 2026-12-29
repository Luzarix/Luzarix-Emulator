// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Layers from a recipe (ADR 0033): a folder with `recipe.json` and the files it names, checked with the line of every
//! refusal, becomes a layer. A recipe is somebody else's file: `paths` and `rules` say what it may read and set.

mod app_entries;
mod apps;
mod build;
#[cfg(test)]
mod build_tests;
mod check;
mod copy;
mod files;
mod format;
mod lines;
mod paths;
mod rules;
mod setup;
#[cfg(test)]
mod tests;

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

pub use build::build;
pub use check::{App, Plan};
pub use copy::Failure;
pub use format::{FILE, Install, Recipe, VERSION, schema_text};
use lines::Lines;

const RECIPE_MAX: u64 = 1 << 20;

/// A refusal or a warning: its line in `recipe.json`, the member it is about and the reason for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub line: usize,
    pub member: String,
    pub message: String,
}

impl Note {
    /// A note about the file as a whole.
    fn whole(message: String) -> Note {
        Note {
            line: 1,
            member: String::new(),
            message,
        }
    }
}

/// What the image gives a recipe to be checked against.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `x86_64` or `arm64`: the image's, or this computer's when no image is named.
    pub arch: String,
    /// 0: no image is named.
    pub api_level: u32,
    /// The image that is named and installed.
    pub image: Option<String>,
    /// The image that is named and not installed.
    pub missing: Option<String>,
    /// Folders of the image's apps, as `product/app/Calendar`, or why they cannot be read; for `remove`.
    pub app_folders: Option<Result<Vec<String>, String>>,
    /// Whether devices of the image can have layers; `None`: no image is named.
    pub mounts_layers: Option<bool>,
    /// Whether devices of the image apply properties, settings, scripts and apps for the user; `None`: no image is named.
    pub applies_setup: Option<bool>,
}

/// A recipe that was read; [`Source::plan`] checks it.
pub struct Source {
    root: PathBuf,
    pub recipe: Recipe,
    lines: Lines,
}

impl Source {
    /// Reads `recipe.json` of the folder `root`. A text that is no recipe is one note with its line.
    pub fn open(root: &Path) -> Result<Source, Note> {
        let path = paths::source(root, FILE).map_err(|e| Note::whole(format!("{FILE}: {e}")))?;
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(RECIPE_MAX + 1).read_to_end(&mut bytes))
            .map_err(|e| Note::whole(format!("{FILE}: {e}")))?;
        if bytes.len() as u64 > RECIPE_MAX {
            return Err(Note::whole(format!("{FILE} is larger than 1 MiB")));
        }
        let text =
            String::from_utf8(bytes).map_err(|_| Note::whole("the text is not UTF-8".into()))?;
        // Editors of Windows may put a mark before the text.
        let text = text.trim_start_matches('\u{feff}');
        let recipe = serde_json::from_str(text).map_err(|e| {
            let message = e.to_string();
            let end = message.rfind(" at line ").unwrap_or(message.len());
            Note {
                line: e.line().max(1),
                ..Note::whole(message[..end].to_string())
            }
        })?;
        Ok(Source {
            root: root.to_path_buf(),
            recipe,
            lines: Lines::of(text),
        })
    }

    /// Checks everything the recipe names; what it would make, with every refusal.
    pub fn plan(&self, facts: &Facts) -> Plan {
        check::plan(self, facts)
    }

    /// What a device has to apply by itself: `properties`, `settings`, `scripts`, `apps`.
    pub fn setup_parts(&self) -> Vec<String> {
        let parts = check::setup_members(self).into_iter();
        parts.map(String::from).collect()
    }

    fn note(&self, member: &str, message: impl Into<String>) -> Note {
        Note {
            line: self.lines.line(member),
            member: member.to_string(),
            message: message.into(),
        }
    }
}

/// The size of the regular file `path`, up to `max`.
fn file_size(path: &Path, max: u64) -> Result<u64, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("a file is expected".into());
    }
    if meta.len() > max {
        return Err(format!("the file is larger than {} MiB", max >> 20));
    }
    Ok(meta.len())
}
