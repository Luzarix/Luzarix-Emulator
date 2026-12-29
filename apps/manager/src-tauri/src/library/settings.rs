// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the manager's user sets (`settings.json` of the config folder). The service reads the same file and has
//! members of its own there (what runs the devices, where packs come from): saving keeps them.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{AppError, AppResult};

const FILE: &str = "settings.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Installed Android images: one folder per image with its `pack.json`. Empty: the service's default.
    #[serde(default)]
    pub images_dir: String,
    /// Closing the manager stops the devices it started (devices of other programs keep running).
    #[serde(default = "on")]
    pub stop_on_exit: bool,
    /// Text copied on a device goes to the computer's clipboard, and Ctrl+V sets the device's (ADR 0035).
    #[serde(default = "on")]
    pub share_clipboard: bool,
}

fn on() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            images_dir: String::new(),
            stop_on_exit: true,
            share_clipboard: true,
        }
    }
}

impl Settings {
    /// The saved settings, or the defaults.
    pub fn load(config_dir: &Path) -> Settings {
        fs::read_to_string(config_dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes the manager's members over the file; an empty images folder is left out.
    pub fn save(&self, config_dir: &Path) -> AppResult<()> {
        self.validate()?;
        let path = config_dir.join(FILE);
        let mut file: Map<String, Value> = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        if self.images_dir.trim().is_empty() {
            file.remove("images_dir");
        } else {
            file.insert("images_dir".into(), self.images_dir.clone().into());
        }
        file.insert("stop_on_exit".into(), self.stop_on_exit.into());
        file.insert("share_clipboard".into(), self.share_clipboard.into());
        fs::create_dir_all(config_dir)?;
        fs::write(path, serde_json::to_string_pretty(&file)?)?;
        Ok(())
    }

    fn validate(&self) -> AppResult<()> {
        let named = self.images_dir.trim();
        if !named.is_empty() && !Path::new(named).is_absolute() {
            return Err(AppError::invalid(
                "The images folder must be an absolute path",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_keeps_the_service_s_members() {
        let dir = std::env::temp_dir().join(format!("luz-manager-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let written = r#"{"images_dir":"old","crosvm":"c.exe","download":{"source":"x"}}"#;
        fs::write(dir.join(FILE), written).unwrap();
        let mut settings = Settings::load(&dir);
        assert_eq!(settings.images_dir, "old");
        settings.images_dir.clear();
        settings.save(&dir).unwrap();
        let saved: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(saved["crosvm"], "c.exe");
        assert_eq!(saved["download"]["source"], "x");
        assert!(saved.get("images_dir").is_none());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn relative_folders_are_refused() {
        let settings = Settings {
            images_dir: "relative".into(),
            ..Settings::default()
        };
        assert!(settings.validate().is_err());
    }
}
