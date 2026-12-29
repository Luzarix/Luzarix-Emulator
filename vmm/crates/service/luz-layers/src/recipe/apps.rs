// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The APK files of a recipe: what they are, whether the image can run them, and their native libraries.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use zip::{CompressionMethod, ZipArchive};

use super::copy::{Failure, Steps, copy};
use super::rules;
use crate::apk::{self, Manifest};

/// Native libraries of one app unpack to at most this much.
const LIBRARIES_MAX: u64 = 1 << 30;
const LIBRARY_FILES_MAX: usize = 2000;
/// Android loads a library out of the APK only from a page boundary.
const PAGE: u64 = 4096;
const BLOCK_MAGIC: &[u8; 16] = b"APK Sig Block 42";
const BLOCK_MAX: u64 = 64 << 20;
/// Signature schemes 2, 3 and 3.1.
const SCHEMES: [u32; 3] = [0x7109_871a, 0xf053_68c0, 0x1b93_ad61];
/// From this Android on an app needs more than a signature of scheme 1.
const SCHEME_2_SINCE: u32 = 30;

/// One APK file.
#[derive(Debug, Clone)]
pub struct Apk {
    pub manifest: Manifest,
    /// Processors its native code is for; empty: it has none.
    pub abis: BTreeSet<String>,
    signed: Signed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signed {
    No,
    /// Only `META-INF/*.RSA` and the like.
    Scheme1,
    Later,
}

/// What an app has to run on.
#[derive(Debug, Clone, Copy)]
pub struct Android<'a> {
    pub arch: &'a str,
    /// 0: not known.
    pub api_level: u32,
}

/// The processor's name inside an APK and in the folder beside a system app.
fn abi(arch: &str) -> (&'static str, &'static str) {
    if arch == "arm64" {
        ("arm64-v8a", "arm64")
    } else {
        ("x86_64", "x86_64")
    }
}

impl Apk {
    pub fn read(path: &Path) -> Result<Apk, String> {
        let not_apk = |e: String| format!("not an APK: {e}");
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let mut archive = ZipArchive::new(file.try_clone().map_err(|e| e.to_string())?)
            .map_err(|e| not_apk(e.to_string()))?;
        let manifest = apk::manifest(&mut archive).map_err(not_apk)?;
        let mut abis = BTreeSet::new();
        let mut scheme1 = false;
        for name in archive.file_names().flatten() {
            if let Some((abi, _)) = library(&name) {
                abis.insert(abi.to_string());
            }
            scheme1 |= name.strip_prefix("META-INF/").is_some_and(|name| {
                [".RSA", ".DSA", ".EC"]
                    .iter()
                    .any(|end| name.ends_with(end))
            });
        }
        let start = archive.central_directory_start();
        let signed = if scheme(&mut file, start).unwrap_or(false) {
            Signed::Later
        } else if scheme1 {
            Signed::Scheme1
        } else {
            Signed::No
        };
        Ok(Apk {
            manifest,
            abis,
            signed,
        })
    }

    /// Why a device with `android` would not take the app.
    pub fn refusal(&self, android: Android) -> Option<String> {
        if let Err(reason) = rules::package(&self.manifest.package) {
            return Some(reason);
        }
        let old = self.signed == Signed::Scheme1 && self.manifest.target_sdk >= SCHEME_2_SINCE;
        if self.signed == Signed::No || old {
            return Some(
                "the APK is not signed: Android does not install it; sign it with `apksigner`"
                    .into(),
            );
        }
        let (wanted, _) = abi(android.arch);
        if !self.abis.is_empty() && !self.abis.contains(wanted) {
            let abis: Vec<&str> = self.abis.iter().map(String::as_str).collect();
            return Some(format!(
                "the app's native code is for {}; the image needs {wanted}",
                abis.join(", ")
            ));
        }
        let min = self.manifest.min_sdk;
        (android.api_level != 0 && min > android.api_level).then(|| {
            format!(
                "the app needs Android API level {min}; the image has {}",
                android.api_level
            )
        })
    }
}

/// `lib/<abi>/<name>.so` → the processor and the file name.
fn library(name: &str) -> Option<(&str, &str)> {
    let (abi, file) = name.strip_prefix("lib/")?.split_once('/')?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
    let fits = !abi.is_empty()
        && file.len() <= 128
        && file.ends_with(".so")
        && !file.starts_with('.')
        && file.chars().all(plain);
    fits.then_some((abi, file))
}

/// Whether the block before the zip directory at `directory` has a signature of scheme 2 or later.
fn scheme(file: &mut File, directory: u64) -> io::Result<bool> {
    let mut end = [0u8; 24];
    let Some(at) = directory.checked_sub(24) else {
        return Ok(false);
    };
    file.seek(SeekFrom::Start(at))?;
    file.read_exact(&mut end)?;
    let number = |bytes: &[u8]| bytes.try_into().map_or(0, u64::from_le_bytes);
    let size = number(&end[..8]);
    if &end[8..] != BLOCK_MAGIC || !(24..=BLOCK_MAX).contains(&size) || size > directory {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(directory - size))?;
    let mut block = vec![0u8; size as usize - 24];
    file.read_exact(&mut block)?;
    let mut rest = block.as_slice();
    while let Some((head, tail)) = rest.split_at_checked(8) {
        let len = usize::try_from(number(head)).unwrap_or(usize::MAX);
        let Some(pair) = tail.get(..len).filter(|pair| pair.len() >= 4) else {
            break;
        };
        let id = u32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
        if SCHEMES.contains(&id) {
            return Ok(true);
        }
        rest = &tail[len..];
    }
    Ok(false)
}

/// Unpacks the native libraries Android cannot load out of `apk` into `<folder>/lib/<processor>/`: a system app gets
/// no help with that from the package installer.
pub fn unpack_libraries(
    apk: &Path,
    folder: &Path,
    arch: &str,
    steps: &mut dyn Steps,
) -> Result<(), Failure> {
    let failed = |e: String| Failure::Other(format!("{}: {e}", apk.display()));
    let (wanted, beside) = abi(arch);
    let file = File::open(apk).map_err(|e| failed(e.to_string()))?;
    let mut archive = ZipArchive::new(file).map_err(|e| failed(e.to_string()))?;
    let (mut left, mut files) = (LIBRARIES_MAX, 0);
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|e| failed(e.to_string()))?;
        let name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        let Some((_, name)) = library(&name).filter(|(abi, _)| *abi == wanted) else {
            continue;
        };
        let in_place = entry.data_start().is_some_and(|at| at % PAGE == 0);
        if entry.compression() == CompressionMethod::Stored && in_place {
            continue;
        }
        files += 1;
        if files > LIBRARY_FILES_MAX {
            return Err(failed("too many native libraries".into()));
        }
        let target = folder.join("lib").join(beside);
        fs::create_dir_all(&target).map_err(|e| failed(e.to_string()))?;
        let mut out = File::create(target.join(name)).map_err(|e| failed(e.to_string()))?;
        let copied = copy(&mut entry.take(left + 1), &mut out, steps)?;
        left = left
            .checked_sub(copied)
            .ok_or_else(|| failed("its native libraries unpack to more than 1 GiB".into()))?;
    }
    Ok(())
}
