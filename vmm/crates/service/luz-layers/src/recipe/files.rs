// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `files` of a recipe: every file with its place in the device, its rights and its owner.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::apps::{Android, Apk};
use super::check::{FILE_MAX, Plan};
use super::format::FileEntry;
use super::{Facts, Source, file_size, paths, rules};

const COUNT_MAX: usize = 10_000;
const ENTRIES_MAX: usize = 1000;
const XML_MAX: u64 = 1 << 20;
const DEFAULT_MODE: u16 = 0o644;

/// One file of the layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCopy {
    pub from: PathBuf,
    /// As `product/media/a.ogg`.
    pub to: String,
    pub size: u64,
    pub mode: u16,
    pub owner: (u16, u16),
}

/// The files of a recipe, and what is at each place already.
#[derive(Debug, Default)]
pub struct Files {
    pub found: Vec<FileCopy>,
    /// In small letters → as written, and whether it is a file. Windows takes `A` and `a` for one file.
    places: HashMap<String, (String, bool)>,
}

impl Files {
    pub fn collect(source: &Source, facts: &Facts, plan: &mut Plan) {
        let entries = &source.recipe.files;
        if entries.len() > ENTRIES_MAX {
            plan.refuse(source.note(
                "files",
                format!("at most {ENTRIES_MAX} entries; name a folder instead"),
            ));
        }
        let mut files = Files::default();
        for (index, entry) in entries.iter().take(ENTRIES_MAX).enumerate() {
            let walk = Walk {
                source,
                facts,
                entry,
                member: format!("files[{index}]"),
            };
            if !walk.run(&mut files, plan) {
                break;
            }
        }
        plan.files = files;
    }

    /// Takes the place `to` for a file and its folders; refuses what is taken otherwise.
    fn place(&mut self, to: &str) -> Result<(), String> {
        let folders = to.match_indices('/').map(|(at, _)| (&to[..at], false));
        for (path, is_file) in folders.chain([(to, true)]) {
            match self.places.get(&path.to_ascii_lowercase()) {
                None => {
                    self.places
                        .insert(path.to_ascii_lowercase(), (path.to_string(), is_file));
                }
                Some((there, _)) if there != path => {
                    return Err(format!(
                        "`/{path}` and `/{there}` differ only in capital letters"
                    ));
                }
                Some((_, false)) if !is_file => {}
                Some((_, true)) if is_file => return Err(format!("`/{path}` is there twice")),
                Some(_) => return Err(format!("`/{path}` is a file and a folder")),
            }
        }
        Ok(())
    }
}

/// One entry of `files`.
struct Walk<'a> {
    source: &'a Source,
    facts: &'a Facts,
    entry: &'a FileEntry,
    member: String,
}

impl Walk<'_> {
    /// `false`: there are too many files, the rest is not looked at.
    fn run(&self, files: &mut Files, plan: &mut Plan) -> bool {
        let mode = self.mode();
        if let Err(reason) = &mode {
            plan.refuse(self.source.note(&format!("{}.mode", self.member), reason));
        }
        let from = paths::source(&self.source.root, &self.entry.from);
        let to = paths::target(&self.entry.to);
        if let Err(reason) = &to {
            let text = format!("{}: {reason}", self.entry.to);
            plan.refuse(self.source.note(&format!("{}.to", self.member), text));
        }
        if let Err(reason) = &from {
            self.refuse(plan, &self.entry.from, reason);
        }
        let (Ok(from), Ok(to), Ok(mode)) = (from, to, mode) else {
            return true;
        };
        let mut queue = vec![(from, to, self.entry.from.clone())];
        let mut found_any = false;
        while let Some((path, to, name)) = queue.pop() {
            if files.found.len() + queue.len() >= COUNT_MAX {
                let text = format!("the recipe has more than {COUNT_MAX} files");
                plan.refuse(self.source.note(&self.member, text));
                return false;
            }
            match self.one(&path, &to, &name, mode, files) {
                Ok(One::File(size)) => {
                    found_any = true;
                    plan.add_size(self.source, &self.member, size);
                }
                Ok(One::Folder(children)) => queue.extend(children),
                Err(reason) => {
                    found_any = true;
                    self.refuse(plan, &name, &reason);
                }
            }
        }
        if !found_any {
            self.refuse(plan, &self.entry.from, "the folder is empty");
        }
        true
    }

    fn refuse(&self, plan: &mut Plan, name: &str, reason: &str) {
        let member = format!("{}.from", self.member);
        plan.refuse(self.source.note(&member, format!("{name}: {reason}")));
    }

    fn mode(&self) -> Result<u16, String> {
        let Some(text) = &self.entry.mode else {
            return Ok(DEFAULT_MODE);
        };
        let digits = text
            .strip_prefix('0')
            .filter(|rest| rest.len() == 3 && rest.bytes().all(|b| (b'0'..=b'7').contains(&b)));
        digits
            .and_then(|digits| u16::from_str_radix(digits, 8).ok())
            .ok_or_else(|| "the rights are written as `0644` or `0755`".to_string())
    }

    /// One file or folder on the way; `to` and `name` are its place in the device and in the recipe's folder.
    fn one(
        &self,
        path: &Path,
        to: &str,
        name: &str,
        mode: u16,
        files: &mut Files,
    ) -> Result<One, String> {
        let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err("it is a link; links are not followed".into());
        }
        if meta.is_dir() {
            let mut children = Vec::new();
            for entry in fs::read_dir(path).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let child = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "a name in it is not UTF-8".to_string())?;
                let place = paths::target(&format!("/{to}/{child}"))
                    .map_err(|reason| format!("{child}: {reason}"))?;
                children.push((entry.path(), place, format!("{name}/{child}")));
                if children.len() > COUNT_MAX {
                    return Err(format!("more than {COUNT_MAX} files"));
                }
            }
            return Ok(One::Folder(children));
        }
        if !paths::is_deep(to) {
            return Err(format!(
                "`/{to}` is not in a folder of its partition; as /product/media/{to}"
            ));
        }
        let size = file_size(path, FILE_MAX)?;
        self.contents(path, to, size)?;
        files.place(to)?;
        files.found.push(FileCopy {
            from: path.to_path_buf(),
            to: to.to_string(),
            size,
            mode,
            owner: self.entry.owner.ids(),
        });
        Ok(One::File(size))
    }

    /// What a file says when the system reads it: packages and declared features.
    fn contents(&self, path: &Path, to: &str, size: u64) -> Result<(), String> {
        let (_, inner) = to.split_once('/').unwrap_or_default();
        let lower = inner.to_ascii_lowercase();
        if lower.ends_with(".apex") || lower.ends_with(".capex") {
            return Err("Android's modules belong to the image".into());
        }
        if lower.ends_with(".apk") {
            if !lower.starts_with("overlay/") {
                return Err(
                    "an app goes into `apps`; only resource overlays go into /product/overlay"
                        .into(),
                );
            }
            let android = Android {
                arch: &self.facts.arch,
                api_level: self.facts.api_level,
            };
            return Apk::read(path)?.refusal(android).map_or(Ok(()), Err);
        }
        if lower.starts_with("etc/permissions/") || lower.starts_with("etc/sysconfig/") {
            if size > XML_MAX {
                return Err("the XML is larger than 1 MiB".into());
            }
            let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
            return rules::features(&text);
        }
        Ok(())
    }
}

enum One {
    File(u64),
    /// Path, place in the device, name in the recipe's folder.
    Folder(Vec<(PathBuf, String, String)>),
}
