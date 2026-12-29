// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Key maps, one file for each app: `keymaps/<package>.json` in the settings folder (ADR 0042). The web interface
//! checks what is in them (`keymap.ts`).

use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// A map is a few kilobytes; a larger file is something else.
pub const LIMIT: u64 = 256 * 1024;

/// Names Windows keeps for devices, whatever follows a dot.
const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];

/// The map's file; refuses anything but the name of an Android package.
fn file(config_dir: &Path, package: &str) -> AppResult<PathBuf> {
    let part = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let mut parts = package.split('.');
    let first = parts.next().unwrap_or_default().to_ascii_lowercase();
    let port = first.len() == 4 && (first.starts_with("com") || first.starts_with("lpt"));
    let device = RESERVED.contains(&first.as_str()) || (port && first.ends_with(|c: char| c.is_ascii_digit()));
    if package.len() > 200 || device || !package.split('.').all(part) {
        return Err(AppError::invalid(format!("No key map can be kept for \"{package}\"")));
    }
    Ok(config_dir.join("keymaps").join(format!("{package}.json")))
}

/// The text of a file of at most `LIMIT`.
pub fn read_limited(path: &Path) -> AppResult<String> {
    let mut text = String::new();
    fs::File::open(path)?.take(LIMIT + 1).read_to_string(&mut text)?;
    if text.len() as u64 > LIMIT {
        return Err(AppError::invalid("The file is too large for a key map"));
    }
    Ok(text)
}

/// The app's map; `None` while it has none.
pub fn load(config_dir: &Path, package: &str) -> AppResult<Option<String>> {
    let path = file(config_dir, package)?;
    match fs::metadata(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        _ => read_limited(&path).map(Some),
    }
}

/// Written beside the old file and renamed over it, so a map is never half written.
pub fn save(config_dir: &Path, package: &str, text: &str) -> AppResult<()> {
    let path = file(config_dir, package)?;
    if text.len() as u64 > LIMIT {
        return Err(AppError::invalid("The key map is too large"));
    }
    fs::create_dir_all(config_dir.join("keymaps"))?;
    let partial = path.with_extension("json.part");
    fs::write(&partial, text)?;
    fs::rename(&partial, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_is_kept_by_its_package() {
        let dir = std::env::temp_dir().join(format!("luz-manager-keymaps-{}", std::process::id()));
        assert_eq!(load(&dir, "com.example.game").unwrap(), None);
        save(&dir, "com.example.game", "{}").unwrap();
        save(&dir, "com.example.game", "{ }").unwrap();
        assert_eq!(load(&dir, "com.example.game").unwrap().as_deref(), Some("{ }"));
        for bad in ["..", "a..b", "a/b", "a\\b", "", "con.game", "lpt1.x"] {
            assert!(load(&dir, bad).is_err(), "{bad}");
        }
        assert!(load(&dir, "com1234.x").is_ok());
        fs::remove_dir_all(dir).ok();
    }
}
