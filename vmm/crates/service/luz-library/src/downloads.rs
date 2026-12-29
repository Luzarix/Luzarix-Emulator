// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where packs are downloaded from (ADR 0028): the member `download` of `settings.json`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::FILE;

/// The repository's release downloads (ADR 0028).
pub const DEFAULT_SOURCE: &str = "https://github.com/Luzarix/Luzarix-Emulator/releases";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Downloads {
    /// The releases to download from; `<source>/latest/download/catalog.json` is the newest catalog.
    #[serde(default = "default_source")]
    pub source: String,
    /// Minisign public keys trusted besides the project's (development, a private mirror).
    #[serde(default)]
    pub trusted_keys: Vec<String>,
}

fn default_source() -> String {
    DEFAULT_SOURCE.into()
}

impl Default for Downloads {
    fn default() -> Self {
        Downloads {
            source: default_source(),
            trusted_keys: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
struct DownloadMember {
    #[serde(default)]
    download: Downloads,
}

impl Downloads {
    /// The saved download settings, or the defaults.
    pub fn load(config_dir: &Path) -> Downloads {
        fs::read_to_string(config_dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<DownloadMember>(&text).ok())
            .map(|member| member.download)
            .unwrap_or_default()
    }

    /// Installed runtime packs, one folder per version (`<data>/runtime-packs/<version>/`).
    pub fn runtime_packs_dir(data_dir: &Path) -> PathBuf {
        data_dir.join("runtime-packs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_settings_default_to_the_releases() {
        let dir =
            std::env::temp_dir().join(format!("luz-library-downloads-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(Downloads::load(&dir).source, DEFAULT_SOURCE);
        fs::write(dir.join(FILE), r#"{"download":{"trusted_keys":["RWQ"]}}"#).unwrap();
        let downloads = Downloads::load(&dir);
        assert_eq!(
            (downloads.source.as_str(), downloads.trusted_keys.len()),
            (DEFAULT_SOURCE, 1)
        );
        fs::remove_dir_all(dir).ok();
    }
}
