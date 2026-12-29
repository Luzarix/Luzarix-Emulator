// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The parts of an Android tombstone (a native crash) the health watcher reports: the process
//! (`>>> /system/bin/x <<<`), the signal (`signal 6 (SIGABRT)`) and the abort message.
//! The guest sends each crash as a text file and a protobuf file into the device's `tombstones` folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::values::unix_ms;

/// A tombstone file is complete when it has not grown for this long.
const SETTLE_MS: i64 = 2000;

/// Text files (`*.txt`) of a folder by name, sorted; empty when it is missing.
pub(crate) fn text_files(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.ends_with(".txt").then(|| (name, entry.path()))
        })
        .collect();
    files.sort();
    files
}

/// Text tombstones of `folder` not in `seen` that stopped growing 2 s before `now_ms`: their time (ms) and
/// text. Each file read goes into `seen`; protobuf copies are read and skipped.
pub(crate) fn arrived(
    folder: &Path,
    seen: &mut HashSet<String>,
    now_ms: i64,
) -> Vec<(i64, String)> {
    let mut found = Vec::new();
    for (name, path) in text_files(folder) {
        if seen.contains(&name) {
            continue;
        }
        let Ok(modified) = std::fs::metadata(&path).and_then(|meta| meta.modified()) else {
            continue;
        };
        let modified_ms = unix_ms(modified);
        if modified_ms > now_ms - SETTLE_MS {
            continue; // still arriving
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        seen.insert(name);
        let text = text_of(&bytes);
        if names_process(&text) {
            found.push((modified_ms, text));
        }
    }
    found
}

/// Whether `text` names a process: a text tombstone, not its protobuf copy.
fn names_process(text: &str) -> bool {
    process(text).is_some()
}

/// The first `>>> name <<<` on one line (at least one character between).
fn process(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(start) = rest.find(">>> ") {
        let after = &rest[start + 4..];
        let line = after.split('\n').next().unwrap_or("");
        let skip = line.chars().next().map_or(0, char::len_utf8);
        if skip > 0
            && let Some(end) = line[skip..].find(" <<<")
        {
            return Some(&line[..skip + end]);
        }
        rest = &rest[start + 1..];
    }
    None
}

/// `NAME` of the first line `signal <digits> (NAME)…`.
fn signal(text: &str) -> Option<&str> {
    text.split('\n').find_map(|line| {
        let rest = line.strip_prefix("signal ")?;
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits == 0 {
            return None;
        }
        let rest = rest[digits..].strip_prefix(" (")?;
        let word = rest.len()
            - rest
                .trim_start_matches(|c: char| c.is_alphanumeric() || c == '_')
                .len();
        (word > 0 && rest[word..].starts_with(')')).then(|| &rest[..word])
    })
}

/// The quoted text of the first line `Abort message: '…'` (up to its last quote).
fn abort_message(text: &str) -> Option<&str> {
    text.split('\n').find_map(|line| {
        let rest = line.strip_prefix("Abort message: '")?;
        rest.rfind('\'').map(|end| &rest[..end])
    })
}

/// `(process, reason)` of a tombstone; `("unknown", "")` when it names neither.
pub fn tombstone_issue(text: &str) -> (String, String) {
    let process =
        process(text).map_or_else(|| "unknown".to_string(), |name| name.trim().to_string());
    let reason: Vec<&str> = [
        signal(text).unwrap_or(""),
        abort_message(text).unwrap_or(""),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect();
    (process, reason.join(" "))
}

/// A file's text as Python's text mode reads it: UTF-8 with replacement, universal newlines.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

#[cfg(test)]
pub(crate) const TOMBSTONE: &str = "*** *** *** *** *** *** *** *** *** *** *** *** *** *** *** ***
Build fingerprint: 'generic/aosp_cf_x86_64_phone/vsoc_x86_64:17/AP4A/1:userdebug/test-keys'
pid: 812, tid: 812, name: surfaceflinger  >>> /system/bin/surfaceflinger <<<
signal 6 (SIGABRT), code -1 (SI_QUEUE), fault addr --------
Abort message: 'no suitable EGLConfig found'
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tombstone_parts() {
        assert_eq!(
            tombstone_issue(TOMBSTONE),
            (
                "/system/bin/surfaceflinger".to_string(),
                "SIGABRT no suitable EGLConfig found".to_string()
            )
        );
        assert_eq!(
            tombstone_issue("garbage"),
            ("unknown".to_string(), String::new())
        );
    }

    #[test]
    fn parts_follow_the_patterns() {
        assert_eq!(process(">>>  <<< x"), None);
        assert_eq!(process(">>> a <<<"), Some("a"));
        assert_eq!(process(">>> >>> b <<<"), Some(">>> b"));
        assert_eq!(process(">>> a\n <<<"), None);
        assert_eq!(signal("signal 11 (SIGSEGV), code 1"), Some("SIGSEGV"));
        assert_eq!(
            signal("signal x (SIGSEGV)\nsignal 9 (SIGKILL)"),
            Some("SIGKILL")
        );
        assert_eq!(
            abort_message("Abort message: 'it's broken' here"),
            Some("it's broken")
        );
        assert_eq!(abort_message("Abort message: 'open"), None);
        assert_eq!(text_of(b"a\r\nb\rc"), "a\nb\nc");
    }
}
