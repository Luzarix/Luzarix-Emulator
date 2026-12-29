// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The apps an image has in the partitions a layer covers, by their folders (ADR 0033): what a recipe may leave out.

use std::path::Path;

use crate::files::Files;
use crate::partitions;
use crate::raw::RawImage;

const PARTITIONS: [&str; 2] = ["product", "system_ext"];
const KINDS: [&str; 2] = ["app", "priv-app"];

/// `product/app/Calendar` and the others of the installed image in `folder`, sorted.
pub fn app_folders(folder: &Path) -> Result<Vec<String>, String> {
    let path = folder.join("img").join("super.img");
    let failed = |e: std::io::Error| format!("super.img: {e}");
    let mut image = RawImage::open(&path).map_err(failed)?;
    let all = partitions::read(&mut image).map_err(failed)?;
    let mut found = Vec::new();
    for name in PARTITIONS {
        let Some(partition) = partitions::find(&all, name) else {
            continue;
        };
        let failed = |e| format!("{name}: {e}");
        let mut files = Files::open(&mut image, partition).map_err(failed)?;
        for kind in KINDS {
            let apps = files.list(kind).map_err(failed)?.into_iter();
            let apps = apps.filter(|(_, folder)| *folder);
            found.extend(apps.map(|(app, _)| format!("{name}/{kind}/{app}")));
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
#[path = "app_folders_tests.rs"]
mod tests;
