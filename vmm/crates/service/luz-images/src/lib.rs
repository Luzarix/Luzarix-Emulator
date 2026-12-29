// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Image import of the `luzd` service: a user's Android build becomes a runtime image folder in the images folder, with
//! a `pack.json` marked imported (ADR 0013); a system image alone becomes one over the board of an installed image
//! (ADR 0047, [`system`]). The test boot is the service's (it runs devices).

#![forbid(unsafe_code)]

mod app_folders;
pub mod bootimg;
mod files;
mod pack;
mod partitions;
mod raw;
pub mod source;
mod sparse;
pub mod system;
mod tables;
#[cfg(test)]
mod testing;
mod vbmeta;

pub use app_folders::app_folders;

use std::fs;
use std::path::{Path, PathBuf};

use source::{NoBuild, REQUIRED_IMAGES, RUNTIME_FILES, Source};

/// The marker of an imported image (the library reads it): source, time, the test boot report.
pub const MARKER: &str = "imported.json";

/// The oldest Android a device may run: older ones no longer get every security fix (ADR 0051).
const LOWEST: (&str, u32) = ("17", 37);

/// Refuses an Android older than [`LOWEST`].
fn refuse_old(android: &str, api_level: u32) -> Result<(), String> {
    let (lowest, level) = LOWEST;
    if api_level < level {
        return Err(format!(
            "this is Android {android}: the emulator runs Android {lowest} and later, older versions are not safe"
        ));
    }
    Ok(())
}

/// An imported image, before its test boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub id: String,
    pub dir: PathBuf,
    pub android: String,
    pub api_level: u32,
}

/// The Android release the boot images state.
struct Parts {
    major: u32,
    minor: u32,
}

/// Writes `kernel`, the ramdisks, `cmdline.txt` and `bootconfig.txt` from the copied boot images in `img`.
fn unpack_boot(img: &Path, out: &Path) -> Result<Parts, String> {
    let read = |name: &str| {
        fs::read(img.join(format!("{name}.img"))).map_err(|e| format!("{name}.img: {e}"))
    };
    let boot = bootimg::read_boot(&read("boot")?).map_err(|e| format!("boot.img: {e}"))?;
    let init =
        bootimg::read_boot(&read("init_boot")?).map_err(|e| format!("init_boot.img: {e}"))?;
    let vendor = bootimg::read_vendor_boot(&read("vendor_boot")?)
        .map_err(|e| format!("vendor_boot.img: {e}"))?;
    if !bootimg::is_x86_64_bzimage(&boot.kernel) {
        return Err("boot.img: the kernel is not an x86_64 bzImage".into());
    }
    let generic = if init.ramdisk.is_empty() {
        &boot.ramdisk
    } else {
        &init.ramdisk
    };
    let cmdline: Vec<&str> = [vendor.cmdline.as_str(), boot.cmdline.as_str()]
        .into_iter()
        .filter(|c| !c.is_empty())
        .collect();
    let write = |name: &str, data: &[u8]| {
        fs::write(out.join(name), data).map_err(|e| format!("{name}: {e}"))
    };
    write("kernel", &boot.kernel)?;
    write("generic_ramdisk", generic)?;
    write("vendor_ramdisk", &vendor.ramdisk)?;
    write("cmdline.txt", cmdline.join(" ").as_bytes())?;
    write("bootconfig.txt", vendor.bootconfig.as_bytes())?;
    let (major, minor, _) = boot
        .android
        .or(init.android)
        .ok_or("boot.img does not state its Android version")?;
    Ok(Parts { major, minor })
}

/// `wanted` when it is free, or a free id `<base>[-N]`.
fn image_id(images_dir: &Path, wanted: Option<&str>, base: &str) -> Result<String, String> {
    let taken =
        |id: &str| images_dir.join(id).exists() || images_dir.join(format!("{id}.import")).exists();
    if let Some(id) = wanted {
        return if taken(id) {
            Err(format!("an image `{id}` is installed already"))
        } else {
            Ok(id.to_string())
        };
    }
    let mut id = base.to_string();
    let mut n = 2;
    while taken(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    Ok(id)
}

fn copy_runtime_files(dir: &Path, out: &Path) -> Result<(), String> {
    for name in RUNTIME_FILES {
        fs::copy(dir.join(name), out.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

/// Imports the build at `source` into `images_dir`; `progress` gets the stage (`check`, `copy`, `index`) and a
/// percentage. A half-done import leaves nothing behind.
pub fn import(
    source: &Path,
    images_dir: &Path,
    wanted_id: Option<&str>,
    progress: &mut dyn FnMut(&str, u8),
) -> Result<Imported, NoBuild> {
    progress("check", 0);
    let from = Source::detect(source)?;
    let images = from.images()?;
    let missing: Vec<&str> = REQUIRED_IMAGES
        .iter()
        .copied()
        .filter(|name| !images.contains_key(*name))
        .collect();
    if !missing.is_empty() {
        return Err(format!("missing images: {}", missing.join(", ")).into());
    }
    if let Source::Runtime(dir) = &from
        && let Some(name) = RUNTIME_FILES.iter().find(|name| !dir.join(name).is_file())
    {
        return Err(format!("the runtime folder has no {name}").into());
    }
    let work = images_dir.join(format!("import-{}.import", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let result = import_into(&from, &images, &work, images_dir, wanted_id, progress);
    if result.is_err() {
        let _ = fs::remove_dir_all(&work);
    }
    result.map_err(NoBuild::Other)
}

fn import_into(
    from: &Source,
    images: &std::collections::BTreeMap<String, u64>,
    work: &Path,
    images_dir: &Path,
    wanted_id: Option<&str>,
    progress: &mut dyn FnMut(&str, u8),
) -> Result<Imported, String> {
    let img = work.join("img");
    fs::create_dir_all(&img).map_err(|e| e.to_string())?;
    let total: u64 = images.values().sum::<u64>().max(1);
    let mut done = 0u64;
    for name in images.keys() {
        from.copy_image(name, &img.join(format!("{name}.img")), &mut |n| {
            done += n;
            progress("copy", (done * 100 / total).min(100) as u8);
        })?;
    }
    let parts = match from {
        Source::Runtime(dir) => {
            let parts = unpack_boot(&img, work)?; // checks the boot images and reads the version
            copy_runtime_files(dir, work)?; // the folder's own files take precedence
            parts
        }
        _ => unpack_boot(&img, work)?,
    };
    let api_level = bootimg::api_level(parts.major)
        .ok_or(format!("Android {} is not known yet", parts.major))?;
    refuse_old(&parts.major.to_string(), api_level)?;
    let own = format!("android-{}-x86_64-imported", parts.major);
    let id = image_id(images_dir, wanted_id, &own)?;
    let android = if parts.minor == 0 {
        parts.major.to_string()
    } else {
        format!("{}.{}", parts.major, parts.minor)
    };
    let about = pack::About {
        id: &id,
        android: &android,
        api_level,
        source: &pack::source_name(from),
        features: pack::source_features(from),
        made_of: None,
    };
    pack::write(work, &about, progress)?;
    let target = images_dir.join(&id);
    fs::rename(work, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    Ok(Imported {
        id,
        dir: target,
        android,
        api_level,
    })
}
