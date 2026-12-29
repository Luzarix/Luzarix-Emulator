// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where the images are and what runs a device (`settings.json` in the config folder, every member optional; the
//! Emulator Manager writes the same file, its extra members are ignored).

use std::fs;
use std::path::{Component, Path, PathBuf};

use luz_api::types::session::Problem;
use serde::Deserialize;

use crate::downloads::Downloads;
use crate::runtimes::RuntimeSource;

pub(crate) const FILE: &str = "settings.json";
/// The runtime folder of this checkout (development) with its `local.json`. A release build names no folder of the machine that built it.
#[cfg(debug_assertions)]
const DEVELOPMENT_RUNTIME: Option<&str> = Some(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../host/runtime"
));
#[cfg(not(debug_assertions))]
const DEVELOPMENT_RUNTIME: Option<&str> = None;
/// Overrides the default runtime folder without editing the settings.
const RUNTIME_ENV: &str = "LUZARIX_EMULATOR_RUNTIME";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Installed Android images: one folder per image with its `pack.json`.
    pub images_dir: PathBuf,
    /// The folder whose `local.json` names what a development checkout uses.
    pub runtime_dir: PathBuf,
    /// The runtime pack: crosvm with the Luzarix patches and what lies beside it.
    pub pack: RuntimeSource,
}

/// `settings.json` as it is on the disk.
#[derive(Deserialize, Default)]
#[serde(default)]
struct SettingsFile {
    images_dir: Option<PathBuf>,
    runtime_dir: Option<PathBuf>,
    crosvm: Option<PathBuf>,
    runtime_exe: Option<PathBuf>,
}

impl SettingsFile {
    fn read(config_dir: &Path) -> SettingsFile {
        fs::read_to_string(config_dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }
}

/// Defaults the runtime's own `local.json` gives (crosvm, an image folder).
#[derive(Deserialize, Default)]
struct RuntimeLocal {
    crosvm: Option<PathBuf>,
    image_dir: Option<PathBuf>,
}

/// A path the file names; an empty one names nothing.
fn named(path: Option<PathBuf>) -> Option<PathBuf> {
    path.filter(|path| !path.as_os_str().is_empty())
}

/// The device runtime `luzvm` named by the member `runtime_exe` (ADR 0027); without it the service looks next to its
/// own program.
pub fn runtime_exe(config_dir: &Path) -> Option<PathBuf> {
    named(SettingsFile::read(config_dir).runtime_exe)
}

impl Settings {
    /// The saved settings; a member the file leaves out has this machine's default.
    pub fn load(config_dir: &Path, data_dir: &Path) -> Settings {
        Settings::from_file(SettingsFile::read(config_dir), data_dir)
    }

    pub fn defaults(data_dir: &Path) -> Settings {
        Settings::from_file(SettingsFile::default(), data_dir)
    }

    fn from_file(file: SettingsFile, data_dir: &Path) -> Settings {
        let runtime_dir = named(file.runtime_dir)
            .or_else(|| std::env::var_os(RUNTIME_ENV).map(PathBuf::from))
            .or_else(|| DEVELOPMENT_RUNTIME.map(|path| normalized(Path::new(path))))
            .unwrap_or_else(|| data_dir.join("runtime"));
        let local: RuntimeLocal = fs::read_to_string(runtime_dir.join("local.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let images_dir = named(file.images_dir)
            .or_else(|| {
                local
                    .image_dir
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
            })
            .unwrap_or_else(|| data_dir.join("images"));
        // Earlier Managers wrote this default into the file; nothing was ever installed there.
        let unset = data_dir.join("runtime").join("crosvm.exe");
        let pack = named(file.crosvm)
            .filter(|crosvm| *crosvm != unset || crosvm.is_file())
            .map(RuntimeSource::Settings)
            .or_else(|| local.crosvm.map(RuntimeSource::Development))
            .unwrap_or_else(|| RuntimeSource::Installed(Downloads::runtime_packs_dir(data_dir)));
        Settings {
            images_dir,
            runtime_dir,
            pack,
        }
    }

    /// The crosvm devices start with now (`None`: no runtime pack is installed).
    pub fn crosvm(&self) -> Option<PathBuf> {
        self.pack.crosvm()
    }

    /// What is missing whatever runs the devices: the runtime pack, the images folder.
    pub fn pack_problems(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        match self.crosvm() {
            None => problems.push(Problem::new(
                "runtime_pack",
                "no runtime pack is installed (`luzctl runtime pull` downloads it)",
            )),
            Some(crosvm) if !crosvm.is_file() => problems.push(Problem::new(
                "runtime_pack",
                format!("no crosvm at {}", crosvm.display()),
            )),
            Some(_) => {}
        }
        if !self.images_dir.is_dir() {
            problems.push(Problem::new(
                "images_folder",
                format!("no images folder {}", self.images_dir.display()),
            ));
        }
        problems
    }
}

/// `a/b/../c` → `a/c` without touching the disk (the development path climbs out of the crate).
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("luz-library-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `settings.json` with `members` over an empty runtime folder (no `local.json`).
    fn load(dir: &Path, members: &str) -> Settings {
        let runtime = dir.join("empty").to_string_lossy().replace('\\', "/");
        let text = format!(r#"{{"runtime_dir":"{runtime}"{members}}}"#);
        fs::write(dir.join(FILE), text).unwrap();
        Settings::load(dir, dir)
    }

    #[test]
    fn the_development_runtime_is_the_checkout_s() {
        let settings = Settings::defaults(Path::new("/data"));
        assert!(
            settings.runtime_dir.ends_with("host/runtime") || settings.runtime_dir.is_absolute()
        );
        assert!(!settings.runtime_dir.to_string_lossy().contains(".."));
    }

    #[test]
    fn the_manager_s_file_reads() {
        let dir = folder("manager");
        let settings = load(
            &dir,
            r#","data_dir":"C:/d","images_dir":"C:/i","crosvm":"C:/c.exe","python":"py","stop_on_exit":true"#,
        );
        assert_eq!(settings.images_dir, PathBuf::from("C:/i"));
        assert_eq!(settings.crosvm(), Some(PathBuf::from("C:/c.exe")));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_clean_machine_takes_the_installed_pack_and_its_own_images_folder() {
        let dir = folder("clean");
        let packs = RuntimeSource::Installed(dir.join("runtime-packs"));
        let settings = load(&dir, "");
        assert_eq!(settings.pack, packs);
        assert_eq!(settings.images_dir, dir.join("images"));
        let ids = |settings: &Settings| -> Vec<String> {
            settings.pack_problems().into_iter().map(|p| p.id).collect()
        };
        assert_eq!(ids(&settings), ["runtime_pack", "images_folder"]);
        let pack = dir.join("runtime-packs/0.1.0");
        fs::create_dir_all(&pack).unwrap();
        fs::create_dir_all(dir.join("images")).unwrap();
        let manifest = r#"{"id":"runtime-windows-x86_64","kind":"runtime","version":"0.1.0",
            "files":[{"path":"crosvm.exe","role":"luzvm","size_bytes":1}]}"#;
        fs::write(pack.join("pack.json"), manifest).unwrap();
        fs::write(pack.join("crosvm.exe"), "x").unwrap();
        assert_eq!(settings.pack_problems(), []);
        // An empty member and the default an earlier Manager wrote name no pack.
        let old = dir
            .join("runtime/crosvm.exe")
            .to_string_lossy()
            .replace('\\', "/");
        assert_eq!(load(&dir, &format!(r#","crosvm":"{old}""#)).pack, packs);
        assert_eq!(load(&dir, r#","crosvm":"""#).pack, packs);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_named_pack_comes_before_the_development_one() {
        let dir = folder("order");
        fs::create_dir_all(dir.join("empty")).unwrap();
        let local = r#"{"crosvm":"D:/data/dev/crosvm.exe","image_dir":"D:/data/images/one"}"#;
        fs::write(dir.join("empty/local.json"), local).unwrap();
        let development = load(&dir, "");
        assert_eq!(
            development.pack,
            RuntimeSource::Development("D:/data/dev/crosvm.exe".into())
        );
        assert_eq!(development.images_dir, PathBuf::from("D:/data/images"));
        let settings = load(&dir, r#","crosvm":"D:/data/named/crosvm.exe""#);
        assert_eq!(
            settings.pack,
            RuntimeSource::Settings("D:/data/named/crosvm.exe".into())
        );
        assert!(settings.pack_problems()[0].message.contains("no crosvm at"));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_runtime_is_named_only_when_the_file_does() {
        let dir = folder("runtime");
        assert_eq!(runtime_exe(&dir), None);
        fs::write(dir.join(FILE), r#"{"runtime_exe":""}"#).unwrap();
        assert_eq!(runtime_exe(&dir), None);
        fs::write(
            dir.join(FILE),
            r#"{"python":"py","runtime_exe":"D:/data/luzvm.exe"}"#,
        )
        .unwrap();
        assert_eq!(runtime_exe(&dir), Some(PathBuf::from("D:/data/luzvm.exe")));
        fs::remove_dir_all(dir).ok();
    }
}
