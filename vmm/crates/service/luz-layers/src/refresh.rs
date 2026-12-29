// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A layer's tree with the newer APKs of apps that updated themselves on a device (`layers.refresh`):
//! each such app's folder gets the device's `base.apk` (under the folder's own name) and its splits; native libraries
//! the APK keeps compressed are extracted next to it, as the package manager would.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use crate::PARTITIONS;

/// Folders of system apps a layer may hold.
const APP_FOLDERS: [&str; 2] = ["app", "priv-app"];

/// The app folders of `tree` (`<partition>/{app,priv-app}/<folder>/`) by the package their APK carries; `package_of`
/// reads an APK's package name.
pub fn app_folders(
    tree: &Path,
    package_of: &dyn Fn(&Path) -> Option<String>,
) -> BTreeMap<String, PathBuf> {
    let mut found = BTreeMap::new();
    for partition in PARTITIONS {
        for kind in APP_FOLDERS {
            let Ok(entries) = fs::read_dir(tree.join(partition).join(kind)) else {
                continue;
            };
            for folder in entries.filter_map(Result::ok).map(|e| e.path()) {
                let package = apks(&folder).iter().find_map(|apk| package_of(apk));
                if let Some(package) = package {
                    found.entry(package).or_insert(folder);
                }
            }
        }
    }
    found
}

fn apks(folder: &Path) -> Vec<PathBuf> {
    let mut apks: Vec<PathBuf> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "apk"))
                .collect()
        })
        .unwrap_or_default();
    apks.sort();
    apks
}

/// The ABI folder of an APK (`lib/<abi>/`) for a device architecture, and the folder name next to a system app.
fn abi(arch: &str) -> (&'static str, &'static str) {
    if arch == "arm64" {
        ("arm64-v8a", "arm64")
    } else {
        ("x86_64", "x86_64")
    }
}

/// Puts the device's files of one app (`base.apk` first, then splits) into its `folder`: the old APKs and `lib/` go;
/// `base.apk` takes the folder's name. Returns the number of native libraries extracted.
pub fn replace(folder: &Path, files: &[PathBuf], arch: &str) -> Result<u32, String> {
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("an app folder without a name")?;
    for old in apks(folder) {
        fs::remove_file(&old).map_err(|e| format!("{}: {e}", old.display()))?;
    }
    let _ = fs::remove_dir_all(folder.join("lib"));
    let mut base = None;
    for file in files {
        let file_name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target = if file_name == "base.apk" {
            folder.join(format!("{name}.apk"))
        } else {
            folder.join(&file_name)
        };
        fs::copy(file, &target).map_err(|e| format!("{}: {e}", file.display()))?;
        if file_name == "base.apk" {
            base = Some(target);
        }
    }
    let base = base.ok_or("the device's files have no base.apk")?;
    extract_libraries(&base, &folder.join("lib"), arch)
}

/// Native libraries stored compressed in `apk` (they cannot be loaded from it) → `<lib>/<arch folder>/`.
fn extract_libraries(apk: &Path, lib: &Path, arch: &str) -> Result<u32, String> {
    let (abi, folder) = abi(arch);
    let prefix = format!("lib/{abi}/");
    let file = File::open(apk).map_err(|e| format!("{}: {e}", apk.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", apk.display()))?;
    let mut extracted = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let full = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        let Some(name) = full.strip_prefix(&prefix).map(str::to_owned) else {
            continue;
        };
        if name.is_empty()
            || name.contains('/')
            || !name.ends_with(".so")
            || entry.compression() == zip::CompressionMethod::Stored
        {
            continue;
        }
        let target = lib.join(folder);
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let mut out = File::create(target.join(&name)).map_err(|e| e.to_string())?;
        io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        extracted += 1;
    }
    Ok(extracted)
}

/// Standard base64 with padding (RFC 4648), as the agent sends the parts of an APK; `None` for anything else.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(
            match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            }
            .into(),
        )
    };
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for quad in bytes.chunks(4) {
        let padding = quad.iter().rev().take_while(|&&c| c == b'=').count();
        if padding > 2 || quad[..4 - padding].contains(&b'=') {
            return None;
        }
        let mut triple = 0u32;
        for &c in &quad[..4 - padding] {
            triple = (triple << 6) | value(c)?;
        }
        triple <<= 6 * padding as u32;
        let decoded = [(triple >> 16) as u8, (triple >> 8) as u8, triple as u8];
        out.extend_from_slice(&decoded[..3 - padding]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn apk(path: &Path, libs: &[(&str, bool)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        zip.start_file(
            "AndroidManifest.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"manifest").unwrap();
        for (name, compressed) in libs {
            let method = if *compressed {
                zip::CompressionMethod::Deflated
            } else {
                zip::CompressionMethod::Stored
            };
            let options = zip::write::SimpleFileOptions::default().compression_method(method);
            zip.start_file(*name, options).unwrap();
            zip.write_all(b"\x7fELF library").unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn base64_reads_what_the_agent_writes() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(decode_base64(encoded).unwrap(), plain.as_bytes());
        }
        assert_eq!(decode_base64("/+8="), Some(vec![0xff, 0xef]));
        assert!(
            decode_base64("Zg=").is_none()
                && decode_base64("Z=g=").is_none()
                && decode_base64("Zm9*").is_none()
        );
    }

    #[test]
    fn an_updated_app_takes_the_place_of_the_old_one() {
        let dir = std::env::temp_dir().join(format!("luz-refresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let folder = dir.join("tree/product/priv-app/GmsCore");
        fs::create_dir_all(folder.join("lib/x86_64")).unwrap();
        apk(&folder.join("GmsCore.apk"), &[]);
        fs::write(folder.join("lib/x86_64/old.so"), b"old").unwrap();
        fs::create_dir_all(dir.join("tree/system_ext/app/Other")).unwrap();
        apk(&dir.join("tree/system_ext/app/Other/Other.apk"), &[]);

        let read = |apk: &Path| -> Option<String> {
            let folder = apk.parent()?.file_name()?.to_string_lossy().into_owned();
            Some(if folder == "GmsCore" {
                "com.google.android.gms".into()
            } else {
                format!("x.{folder}")
            })
        };
        let folders = app_folders(&dir.join("tree"), &read);
        assert_eq!(folders["com.google.android.gms"], folder);
        assert_eq!(folders["x.Other"], dir.join("tree/system_ext/app/Other"));

        let pulled = dir.join("pulled");
        fs::create_dir_all(&pulled).unwrap();
        apk(
            &pulled.join("base.apk"),
            &[
                ("lib/x86_64/libgms.so", true),
                ("lib/x86_64/libstored.so", false),
                ("lib/arm64-v8a/libarm.so", true),
            ],
        );
        apk(&pulled.join("split_config.x86_64.apk"), &[]);
        let files = [
            pulled.join("base.apk"),
            pulled.join("split_config.x86_64.apk"),
        ];
        assert_eq!(replace(&folder, &files, "x86_64").unwrap(), 1);
        let mut names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["GmsCore.apk", "lib", "split_config.x86_64.apk"]);
        assert!(folder.join("lib/x86_64/libgms.so").is_file());
        assert!(
            !folder.join("lib/x86_64/old.so").exists()
                && !folder.join("lib/x86_64/libstored.so").exists()
        );
        assert!(replace(&folder, &[pulled.join("split_config.x86_64.apk")], "x86_64").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
