// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Windows only: is Microsoft's Visual C++ runtime (x64) installed (ADR 0026)? The runtime pack is built with MSVC and
//! imports `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll`; Microsoft's own Visual C++ Redistributable
//! installs them, Luzarix does not ship them.
//!
//! The installed version is what Microsoft documents for this purpose: the values `Installed`, `Major`, `Minor` and
//! `Bld` under `HKLM\SOFTWARE\[Wow6432Node\]Microsoft\VisualStudio\14.0\VC\Runtimes\x64`. The three libraries must
//! also be in the system folder.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::registry::local_machine_dword;

/// Microsoft's permanent link to the latest supported x64 Redistributable.
pub const DOWNLOAD_URL: &str = "https://aka.ms/vc14/vc_redist.x64.exe";
/// The two places the Redistributable writes its version to (the 64-bit view of the registry is read).
const KEYS: [&str; 2] = [
    r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
    r"SOFTWARE\Wow6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
];
/// The libraries of the runtime that our binaries import, in the system folder. The runtime pack builder
/// (`host/runtime/tools/build_pack.py`, `SYSTEM_PREREQUISITES`) accepts imports of exactly these; extend both together.
pub const FILES: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];
/// The oldest runtime the programs run on: the C++ library of Visual Studio 2022 17.10, whose runtime the libraries of
/// a pack need as a floor. Raise it when a build starts to need a newer one.
pub const MINIMUM: Version = Version {
    major: 14,
    minor: 40,
    build: 0,
};

/// The version of an installed runtime; ordered by its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
}

impl fmt::Display for Version {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.build == 0 {
            write!(out, "{}.{}", self.major, self.minor)
        } else {
            write!(out, "{}.{}.{}", self.major, self.minor, self.build)
        }
    }
}

/// What this computer has of the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Installed, recent enough, its libraries are there.
    Ready(Version),
    /// No runtime is registered.
    Missing,
    /// Registered, older than [`MINIMUM`].
    Old(Version),
    /// Registered, but some of [`FILES`] are not in the system folder.
    FilesMissing {
        version: Version,
        files: Vec<&'static str>,
    },
}

impl Status {
    /// Programs can run.
    pub fn is_ready(&self) -> bool {
        matches!(self, Status::Ready(_))
    }

    /// One line, in English.
    pub fn message(&self) -> String {
        match self {
            Status::Ready(version) => format!("the Visual C++ runtime {version} is installed"),
            Status::Missing => "the Visual C++ runtime (x64) is not installed".into(),
            Status::Old(version) => {
                format!("the Visual C++ runtime {version} is older than the required {MINIMUM}")
            }
            Status::FilesMissing { version, files } => format!(
                "the Visual C++ runtime {version} is installed but {} is missing",
                files.join(", ")
            ),
        }
    }

    /// What the user can do about it; `None` when nothing is needed.
    pub fn hint(&self) -> Option<String> {
        match self {
            Status::Ready(_) => None,
            Status::Missing | Status::Old(_) => Some(format!(
                "Install Microsoft's Visual C++ Redistributable (x64) from {DOWNLOAD_URL}, then run the check again."
            )),
            Status::FilesMissing { .. } => Some(format!(
                "Repair it: run Microsoft's Visual C++ Redistributable (x64) from {DOWNLOAD_URL}, then run the check again."
            )),
        }
    }
}

/// Reads the registry and the system folder.
pub fn status() -> io::Result<Status> {
    Ok(classify(installed()?, missing_files(&system_folder())))
}

/// The status for a registered version (`None`: none) and the libraries missing from the system folder.
pub fn classify(found: Option<Version>, missing: Vec<&'static str>) -> Status {
    match found {
        None => Status::Missing,
        Some(version) if version < MINIMUM => Status::Old(version),
        Some(version) if !missing.is_empty() => Status::FilesMissing {
            version,
            files: missing,
        },
        Some(version) => Status::Ready(version),
    }
}

/// The newest runtime the registry records, `None` when none is installed.
fn installed() -> io::Result<Option<Version>> {
    let mut newest = None;
    for key in KEYS {
        if local_machine_dword(key, "Installed")? != Some(1) {
            continue;
        }
        let part = |name: &str| local_machine_dword(key, name).map(Option::unwrap_or_default);
        let version = Version {
            major: part("Major")?,
            minor: part("Minor")?,
            build: part("Bld")?,
        };
        newest = newest.max(Some(version));
    }
    Ok(newest)
}

fn system_folder() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("System32")
}

/// Which of [`FILES`] are not in `folder`.
pub fn missing_files(folder: &Path) -> Vec<&'static str> {
    FILES
        .into_iter()
        .filter(|file| !folder.join(file).is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(minor: u32, build: u32) -> Version {
        Version {
            major: 14,
            minor,
            build,
        }
    }

    #[test]
    fn a_current_runtime_is_ready() {
        let status = classify(Some(version(44, 35211)), Vec::new());
        assert_eq!(status, Status::Ready(version(44, 35211)));
        assert!(status.is_ready());
        assert_eq!(
            status.message(),
            "the Visual C++ runtime 14.44.35211 is installed"
        );
        assert_eq!(status.hint(), None);
    }

    #[test]
    fn no_runtime_names_microsofts_download() {
        let status = classify(None, Vec::new());
        assert_eq!(status, Status::Missing);
        assert!(!status.is_ready());
        assert!(status.hint().unwrap().contains(DOWNLOAD_URL));
    }

    #[test]
    fn an_old_runtime_is_not_ready() {
        let status = classify(Some(version(32, 31332)), Vec::new());
        assert_eq!(status, Status::Old(version(32, 31332)));
        assert!(status.message().contains("14.32.31332"));
        assert!(status.message().contains("14.40"));
    }

    #[test]
    fn the_floor_itself_is_enough() {
        assert!(classify(Some(version(40, 0)), Vec::new()).is_ready());
        assert!(classify(Some(version(40, 33807)), Vec::new()).is_ready());
        assert!(
            classify(
                Some(Version {
                    major: 15,
                    minor: 0,
                    build: 1
                }),
                Vec::new()
            )
            .is_ready()
        );
    }

    #[test]
    fn a_registered_runtime_without_its_files_is_not_ready() {
        let status = classify(Some(version(44, 35211)), vec!["msvcp140.dll"]);
        assert!(!status.is_ready());
        assert!(status.message().contains("msvcp140.dll is missing"));
        assert!(status.hint().unwrap().starts_with("Repair it"));
    }

    #[test]
    fn missing_files_lists_what_is_absent() {
        let folder = std::env::temp_dir().join(format!("luz-vc-runtime-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("msvcp140.dll"), b"").unwrap();
        assert_eq!(
            missing_files(&folder),
            vec!["vcruntime140.dll", "vcruntime140_1.dll"]
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn this_computer_answers() {
        let status = status().unwrap();
        assert!(!status.message().is_empty());
    }
}
