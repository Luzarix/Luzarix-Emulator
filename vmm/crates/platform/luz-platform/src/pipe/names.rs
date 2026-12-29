// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The names of the pipes that are open on this computer, whoever serves them.

/// The names without `\\.\pipe\`; none on a host without named pipes or when Windows does not tell.
pub fn open_names() -> Vec<String> {
    #[cfg(windows)]
    if let Ok(entries) = std::fs::read_dir(r"\\.\pipe\") {
        return entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
    }
    Vec::new()
}
