// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where the service keeps the user's data: one folder for devices, logs and state, one for settings.
//!
//! Windows: `%LOCALAPPDATA%\com.luzarix.emulator` (device disks need a fast local disk) and
//! `%APPDATA%\com.luzarix.emulator` — the folders the Emulator Manager used, so its devices stay. Tests and
//! portable setups override them with `LUZD_DATA_DIR` and `LUZD_CONFIG_DIR`.

use std::io;
use std::path::{Path, PathBuf};

const APP_FOLDER: &str = "com.luzarix.emulator";

/// The service's folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDirs {
    /// Devices (`devices/<id>/`), the service log and its state.
    pub data: PathBuf,
    /// `settings.json`.
    pub config: PathBuf,
}

impl DataDirs {
    /// The folders of this user, from the environment.
    pub fn of_user() -> io::Result<DataDirs> {
        Ok(DataDirs {
            data: folder("LUZD_DATA_DIR", "LOCALAPPDATA")?,
            config: folder("LUZD_CONFIG_DIR", "APPDATA")?,
        })
    }

    /// Both folders under one root (tests).
    pub fn under(root: &Path) -> DataDirs {
        DataDirs {
            data: root.join("data"),
            config: root.join("config"),
        }
    }

    pub fn devices(&self) -> PathBuf {
        self.data.join("devices")
    }

    pub fn device(&self, id: &str) -> PathBuf {
        self.devices().join(id)
    }

    /// Says that the devices here were through `absent_values`.
    pub(crate) fn absent_values(&self) -> PathBuf {
        self.devices().join("absent-values.json")
    }

    /// The user's layers (`layers/<id>/`, ADR 0012).
    pub fn layers(&self) -> PathBuf {
        self.data.join("layers")
    }

    /// Prepared disks of the images (`prepared/<image id>/`, ADR 0029).
    pub fn prepared(&self) -> PathBuf {
        self.data.join("prepared")
    }

    /// The list of proxies (ADR 0049).
    pub fn proxies(&self) -> PathBuf {
        self.data.join("proxies")
    }

    /// What the service keeps between runs and may lose: the runtime's GPU check, pipeline caches (ADR 0018).
    pub fn cache(&self) -> PathBuf {
        self.data.join("cache")
    }

    /// Diagnostic bundles, the newest ones (ADR 0045).
    pub fn diagnostics(&self) -> PathBuf {
        self.data.join("diagnostics")
    }

    pub fn log(&self) -> PathBuf {
        self.data.join("luzd.log")
    }
}

fn folder(override_var: &str, base_var: &str) -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os(override_var) {
        return Ok(PathBuf::from(path));
    }
    let base = std::env::var_os(base_var)
        .or_else(|| std::env::var_os("HOME"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{base_var} is not set")))?;
    Ok(PathBuf::from(base).join(APP_FOLDER))
}
