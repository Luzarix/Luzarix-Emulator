// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A checked recipe becomes a layer: its files go into a tree, the tree into an erofs image.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use super::check::{Plan, TOTAL_MAX};
use super::copy::{Failure, Steps, copy};
use super::format::Install;
use super::{Facts, Source, apps, paths, setup};
use crate::erofs::{Access, Extras};
use crate::{Built, IMAGE, LABEL, PARTITIONS, RecipeParts, allowlist, erofs};

/// Told the stage and its percentage; `true` ends the build.
pub type Progress<'a> = &'a mut dyn FnMut(&str, u8) -> bool;

struct Staging<'a, 'b> {
    source: &'a Source,
    plan: &'a Plan,
    facts: &'a Facts,
    tree: &'a Path,
    extras: Extras,
    progress: Progress<'b>,
    stage: &'static str,
    total: u64,
    done: u64,
}

impl Steps for Staging<'_, '_> {
    fn copied(&mut self, bytes: u64) -> Result<(), Failure> {
        self.done += bytes;
        let percent = (self.done * 100 / self.total.max(1)).min(99) as u8;
        if (self.progress)(self.stage, percent) {
            return Err(Failure::Cancelled);
        }
        Ok(())
    }
}

fn other(error: impl ToString) -> Failure {
    Failure::Other(error.to_string())
}

/// Builds the layer of `source`, checked as `plan` against `facts`, into the folder `dir` (created); a sibling `.work`
/// folder holds the files meanwhile and is gone at the end. After a failure the caller deletes `dir`.
pub fn build(
    source: &Source,
    facts: &Facts,
    plan: &Plan,
    dir: &Path,
    progress: Progress,
) -> Result<Built, Failure> {
    if !plan.problems.is_empty() {
        return Err(Failure::Refused(plan.problems.clone()));
    }
    let work = dir.with_extension("work");
    let _ = fs::remove_dir_all(&work);
    let tree = work.join("tree");
    fs::create_dir_all(&tree).map_err(other)?;
    let staging = Staging {
        source,
        plan,
        facts,
        tree: &tree,
        extras: Extras::default(),
        progress,
        stage: "read",
        total: plan.size_bytes,
        done: 0,
    };
    let built = staging.run(dir);
    let _ = fs::remove_dir_all(&work);
    built
}

impl Staging<'_, '_> {
    fn run(mut self, dir: &Path) -> Result<Built, Failure> {
        let (plan, facts) = (self.plan, self.facts);
        for file in &plan.files.found {
            self.put(&file.from, &file.to, Some(file.size))?;
            let access = Access {
                mode: file.mode,
                uid: file.owner.0,
                gid: file.owner.1,
            };
            self.extras.access.insert(file.to.clone(), access);
        }
        self.system_apps()?;
        for folder in &plan.removed {
            let kind = folder.rsplit_once('/').map_or("", |(kind, _)| kind);
            fs::create_dir_all(self.tree.join(kind)).map_err(other)?;
            self.extras.removed.insert(folder.clone());
        }
        let (mut packages, mut added_permissions) = (BTreeSet::new(), 0);
        let there = |p: &&str| self.tree.join(p).is_dir();
        let partitions: Vec<&str> = PARTITIONS.into_iter().filter(there).collect();
        for partition in &partitions {
            let completion = allowlist::complete(&self.tree.join(partition)).map_err(other)?;
            added_permissions += completion.added.values().map(Vec::len).sum::<usize>() as u32;
            packages.extend(completion.packages);
        }
        packages.extend(plan.apps.iter().map(|app| app.package.clone()));
        let build = self.build_id();
        self.setup(&build)?;
        let size_bytes = self.image(dir)?;
        Ok(Built {
            arch: Some(facts.arch.clone()),
            api_level: facts.api_level,
            partitions: partitions.into_iter().map(String::from).collect(),
            packages: packages.into_iter().collect(),
            added_permissions,
            google_services: false,
            source_name: self
                .source
                .root
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            source_sha256: None,
            size_bytes,
            added_at_ms: now().as_millis() as u64,
            recipe: Some(RecipeParts {
                image: facts.image.clone(),
                removed: plan.removed.clone(),
                setup: self.source.setup_parts(),
            }),
        })
    }

    /// Copies one file of the recipe to `to` in the tree; `size` is what the check saw.
    fn put(&mut self, from: &Path, to: &str, size: Option<u64>) -> Result<(), Failure> {
        let failed = |e: String| Failure::Other(format!("{}: {e}", from.display()));
        let target = self.tree.join(to);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(|e| failed(e.to_string()))?;
        }
        let mut file = File::open(from).map_err(|e| failed(e.to_string()))?;
        paths::inside(&self.source.root, from).map_err(failed)?;
        let mut out = File::create(&target).map_err(|e| failed(e.to_string()))?;
        let limit = size.unwrap_or(TOTAL_MAX);
        let copied = copy(&mut io::Read::take(&mut file, limit + 1), &mut out, self)?;
        if size.is_some_and(|size| size != copied) {
            return Err(failed("the file changed while the layer was made".into()));
        }
        Ok(())
    }

    /// Apps that become a part of the system: a folder each, with the native libraries beside the APK.
    fn system_apps(&mut self) -> Result<(), Failure> {
        let plan = self.plan;
        for app in &plan.apps {
            let kind = match app.install {
                Install::System => "app",
                Install::Privileged => "priv-app",
                Install::User => continue,
            };
            let folder = format!("product/{kind}/{}", app.package);
            for (number, file) in app.files.iter().enumerate() {
                let name = if number == 0 {
                    format!("{}.apk", app.package)
                } else {
                    format!("split_{number}.apk")
                };
                self.put(file, &format!("{folder}/{name}"), None)?;
                let copy = self.tree.join(&folder).join(name);
                let folder = self.tree.join(&folder);
                apps::unpack_libraries(&copy, &folder, &self.facts.arch, self)?;
            }
        }
        Ok(())
    }

    /// Another id for every build, also of the same recipe.
    fn build_id(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.source.recipe.name.as_bytes());
        hasher.update(now().as_nanos().to_le_bytes());
        hasher.update(std::process::id().to_le_bytes());
        hasher.update(self.tree.as_os_str().as_encoded_bytes());
        let digest = hasher.finalize();
        digest[..16].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn setup(&mut self, build: &str) -> Result<(), Failure> {
        let (source, plan) = (self.source, self.plan);
        let Some(setup) = setup::of(source, plan, build) else {
            return Ok(());
        };
        let folder = self.tree.join(setup::FOLDER);
        fs::create_dir_all(folder.join("scripts")).map_err(other)?;
        let text = serde_json::to_string_pretty(&setup).map_err(other)?;
        fs::write(folder.join(setup::MANIFEST), text + "\n").map_err(other)?;
        let user = plan.apps.iter().filter(|app| app.install == Install::User);
        for (index, app) in user.enumerate() {
            for (number, file) in app.files.iter().enumerate() {
                let to = format!("{}/{}", setup::FOLDER, setup::app_file(index, number));
                self.put(file, &to, None)?;
            }
        }
        for (index, (_, path)) in plan.scripts.iter().enumerate() {
            paths::inside(&source.root, path).map_err(other)?;
            let text = fs::read(path).map_err(other)?;
            // `sh` takes the CR of Windows' line ends for a part of the command.
            let mut lines = Vec::with_capacity(text.len());
            for (at, byte) in text.iter().enumerate() {
                if *byte != b'\r' || text.get(at + 1) != Some(&b'\n') {
                    lines.push(*byte);
                }
            }
            fs::write(folder.join(setup::script_file(index)), lines).map_err(other)?;
        }
        Ok(())
    }

    fn image(&mut self, dir: &Path) -> Result<u64, Failure> {
        (self.stage, self.done) = ("build", 0);
        self.total = 0;
        fs::create_dir_all(dir).map_err(other)?;
        let extras = std::mem::take(&mut self.extras);
        let image = dir.join(IMAGE);
        let tree = self.tree;
        let summary = erofs::build_with(tree, &image, LABEL, &extras, &mut |bytes, total| {
            self.total = total;
            self.copied(bytes).is_ok()
        });
        match summary {
            Ok(summary) => {
                (self.progress)(self.stage, 100);
                Ok(summary.size_bytes)
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => Err(Failure::Cancelled),
            Err(e) => Err(other(e)),
        }
    }
}

fn now() -> std::time::Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}
