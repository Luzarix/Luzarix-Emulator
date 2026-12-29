// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A system image of the user's over the board of an installed image (ADR 0047): checked first, with nothing of the
//! result written, then put together: the base's kernel, ramdisks, `vendor` and `odm`, the user's `system`, and a
//! `vbmeta` that claims nothing.

mod board;
mod check;
mod disk;
mod facts;
mod features;
mod packed;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::pack::{self, About};
use crate::source::{REQUIRED_IMAGES, RUNTIME_FILES};
use crate::{Imported, image_id, vbmeta};
use board::{Board, Given};
use check::System;
use disk::Plan;
use packed::Packed;

/// The base's parts a Generic System Image brings itself.
const PRODUCT: &str = "product";
const SYSTEM_EXT: &str = "system_ext";
const BOOTCONFIG: &str = "bootconfig.txt";
const WALLPAPERS: &str = "wallpapers.json";

/// The installed image whose board the system gets.
#[derive(Debug, Clone, Copy)]
pub struct Base<'a> {
    pub id: &'a str,
    pub version: &'a str,
    pub dir: &'a Path,
    /// `android.features` of its pack.
    pub features: &'a [String],
}

/// Where the result goes.
pub struct Target<'a> {
    pub images_dir: &'a Path,
    pub id: Option<&'a str>,
    /// Fails when the disk of the images has no room for so many bytes.
    pub room: &'a dyn Fn(u64) -> Result<(), String>,
}

/// Why there is no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The file or the base: one sentence.
    Image(String),
    /// The disk.
    Room(String),
}

impl From<String> for Refused {
    fn from(message: String) -> Refused {
        Refused::Image(message)
    }
}

impl From<&str> for Refused {
    fn from(message: &str) -> Refused {
        Refused::Image(message.into())
    }
}

/// The folder an import works in; gone with it, unless it became the image.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Makes an image of the system image at `source` and the board of `base`; `progress` gets the stage (`unpack` for a
/// packed file, `check`, `copy`, `index`) and a percentage. An import that fails leaves nothing behind.
pub fn import(
    source: &Path,
    base: &Base,
    target: &Target,
    progress: &mut dyn FnMut(&str, u8),
) -> Result<Imported, Refused> {
    progress("check", 0);
    let packed = Packed::of(source)?;
    let mut board = Board::open(base)?;
    if let Some(id) = target.id {
        image_id(target.images_dir, Some(id), id)?;
    }
    let work = Work(
        target
            .images_dir
            .join(format!("import-{}.import", std::process::id())),
    );
    let _ = fs::remove_dir_all(&work.0);
    let mut path = source.to_path_buf();
    if packed != Packed::Plain {
        let most = disk::room(&board.tables, &[PRODUCT, SYSTEM_EXT])?;
        let least = fs::metadata(source).map_or(0, |meta| meta.len());
        (target.room)(least).map_err(Refused::Room)?;
        fs::create_dir_all(&work.0).map_err(|e| e.to_string())?;
        path = work.0.join("system.unpacked");
        packed.unpack(source, &path, most, &mut |percent| {
            progress("unpack", percent)
        })?;
        progress("check", 0);
    }
    let mut given = Given::open(&path, &mut board)?;
    let plan = Plan::of(&board.tables, given.image.bytes(), &given.own())?;
    let features = features::found(base.features, &mut |partition, path| {
        given.has(&mut board, partition, path)
    })?;
    let links = links(base.dir, given.facts.product)?;
    let copied: u64 = links.iter().map(|(_, bytes)| bytes).sum();
    (target.room)(plan.bytes() + copied).map_err(Refused::Room)?;
    progress("check", 100);
    fs::create_dir_all(work.0.join("img")).map_err(|e| e.to_string())?;
    let mut done = 0u64;
    plan.write(
        &mut board.image,
        &mut given.image,
        &work.0.join("img/super.img"),
        &mut |bytes| {
            done += bytes;
            progress("copy", (done * 100 / plan.bytes().max(1)).min(100) as u8);
        },
    )?;
    let has_agent = features.iter().any(|feature| feature == features::AGENT);
    let (facts, notes) = (given.facts.clone(), given.notes(base, has_agent));
    drop((given, board));
    if packed != Packed::Plain {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    share(base.dir, &work.0, &links)?;
    verification_off(base.dir, &work.0)?;
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    let made_of = json!({ "base": base.id, "base_version": base.version, "system": name, "build": facts.build,
                          "notes": notes });
    finish(&work.0, target, &facts, &name, features, made_of, progress).map_err(Refused::Image)
}

/// The files of the base the result has too, with their sizes.
fn links(base: &Path, own_product: bool) -> Result<Vec<(String, u64)>, String> {
    let mut names: Vec<String> = RUNTIME_FILES
        .iter()
        .filter(|name| **name != BOOTCONFIG)
        .map(|name| (*name).to_string())
        .collect();
    let images = REQUIRED_IMAGES.iter().chain(&["userdata"]);
    names.extend(
        images
            .filter(|name| !["super", "vbmeta"].contains(name))
            .map(|name| format!("img/{name}.img")),
    );
    // The wallpapers lie in the base's `product`.
    if !own_product {
        names.push(WALLPAPERS.into());
    }
    let mut found = Vec::new();
    for name in names {
        match fs::metadata(base.join(&name)) {
            Ok(meta) if meta.is_file() => found.push((name, meta.len())),
            _ if [WALLPAPERS, "img/userdata.img"].contains(&name.as_str()) => {}
            _ => return Err(format!("the base has no {name}")),
        }
    }
    Ok(found)
}

/// The base's files in the result: the same ones where the disk can, copies where not.
fn share(base: &Path, out: &Path, links: &[(String, u64)]) -> Result<(), String> {
    for (name, _) in links {
        let (from, to) = (base.join(name), out.join(name));
        if fs::hard_link(&from, &to).is_err() {
            fs::copy(&from, &to).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    Ok(())
}

fn verification_off(base: &Path, out: &Path) -> Result<(), String> {
    fs::write(out.join("img/vbmeta.img"), vbmeta::open()).map_err(|e| format!("vbmeta: {e}"))?;
    let text = fs::read_to_string(base.join(BOOTCONFIG));
    let text = text.map_err(|e| format!("the base's {BOOTCONFIG}: {e}"))?;
    fs::write(out.join(BOOTCONFIG), vbmeta::bootconfig(&text)).map_err(|e| e.to_string())
}

fn finish(
    work: &Path,
    target: &Target,
    facts: &System,
    source: &str,
    features: Vec<String>,
    made_of: serde_json::Value,
    progress: &mut dyn FnMut(&str, u8),
) -> Result<Imported, String> {
    let release = &facts.release;
    let major = release.android.split('.').next().unwrap_or_default();
    let wanted = format!("android-{major}-x86_64-system");
    let id = image_id(target.images_dir, target.id, &wanted)?;
    let about = About {
        id: &id,
        android: &release.android,
        api_level: release.api_level,
        source,
        features,
        made_of: Some(made_of),
    };
    pack::write(work, &about, progress)?;
    let dir = target.images_dir.join(&id);
    fs::rename(work, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(Imported {
        id,
        dir,
        android: release.android.clone(),
        api_level: release.api_level,
    })
}

#[cfg(test)]
mod tests;
