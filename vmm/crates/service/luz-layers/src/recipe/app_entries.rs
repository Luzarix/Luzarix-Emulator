// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `apps` of a recipe: every APK file is read, and a plan gets the app or the reason why a device would not take it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use super::apps::{Android, Apk};
use super::check::{App, FILE_MAX, Plan};
use super::{Facts, Source, file_size, paths};

pub(super) const APPS_MAX: usize = 200;
const SPLITS_MAX: usize = 64;

/// One APK file of the recipe; its refusal goes into the plan.
fn apk(
    source: &Source,
    facts: &Facts,
    plan: &mut Plan,
    member: &str,
    path: &str,
) -> Option<(PathBuf, Apk)> {
    let android = Android {
        arch: &facts.arch,
        api_level: facts.api_level,
    };
    let read = || {
        let found = paths::source(&source.root, path)?;
        let size = file_size(&found, FILE_MAX)?;
        let apk = Apk::read(&found)?;
        apk.refusal(android).map_or(Ok((found, size, apk)), Err)
    };
    match read() {
        Ok((found, size, apk)) => {
            plan.add_size(source, member, size);
            Some((found, apk))
        }
        Err(reason) => {
            plan.refuse(source.note(member, format!("{path}: {reason}")));
            None
        }
    }
}

pub(super) fn apps(source: &Source, facts: &Facts, plan: &mut Plan) {
    let mut packages = BTreeSet::new();
    for (index, entry) in source.recipe.apps.iter().take(APPS_MAX).enumerate() {
        let member = format!("apps[{index}].file");
        let Some((base, base_apk)) = apk(source, facts, plan, &member, &entry.file) else {
            continue;
        };
        let package = base_apk.manifest.package.clone();
        if base_apk.manifest.split.is_some() {
            let text =
                "this is a split of an app: name its base APK here and this file in `splits`";
            plan.refuse(source.note(&member, text));
        }
        if !packages.insert(package.to_ascii_lowercase()) {
            plan.refuse(source.note(&member, format!("the app `{package}` is there twice")));
        }
        if package.starts_with("com.android.") {
            let text = format!(
                "`{package}` may be an app of the image; a device does not take it when the signatures differ"
            );
            plan.warnings.push(source.note(&member, text));
        }
        if entry.splits.len() > SPLITS_MAX {
            let text = format!("at most {SPLITS_MAX} entries");
            plan.refuse(source.note(&format!("apps[{index}].splits"), text));
        }
        let mut files = vec![base];
        for (number, split) in entry.splits.iter().take(SPLITS_MAX).enumerate() {
            let member = format!("apps[{index}].splits[{number}]");
            let Some((path, split_apk)) = apk(source, facts, plan, &member, split) else {
                continue;
            };
            let manifest = split_apk.manifest;
            if manifest.package != package || manifest.split.is_none() {
                plan.refuse(source.note(&member, format!("{split}: not a split of `{package}`")));
            }
            files.push(path);
        }
        plan.apps.push(App {
            package,
            version_name: base_apk.manifest.version_name,
            install: entry.install,
            files,
        });
    }
}
