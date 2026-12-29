// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Rules of `lea/1` the schema states but serde does not check (`docs/api.md`, "Devices"), and the ADB
//! port range.

use std::net::{Ipv4Addr, TcpListener};

use luz_api::types::common::Labels;

/// The service's ADB bridge ports on 127.0.0.1: apart from the Google emulator's 5554–5585.
pub const ADB_PORTS: std::ops::RangeInclusive<u16> = 7100..=7299;
const MAX_NAME_CHARS: usize = 64;
const MAX_LABELS: usize = 32;
const MAX_LABEL_KEY: usize = 64;
const MAX_LABEL_VALUE: usize = 256;

/// A device name: 1–64 characters, no control characters, no space at either end.
pub fn check_name(name: &str) -> Result<(), String> {
    let count = name.chars().count();
    if count == 0 || count > MAX_NAME_CHARS {
        return Err(format!("a name has 1–{MAX_NAME_CHARS} characters"));
    }
    if name.chars().any(char::is_control) {
        return Err("a name has no control characters".into());
    }
    if name.trim() != name {
        return Err("a name has no space at either end".into());
    }
    Ok(())
}

/// Names are unique ignoring case.
pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// At most 32 labels; keys `[a-z0-9._/-]` starting and ending with a letter or digit; values up to 256
/// characters.
pub fn check_labels(labels: &Labels) -> Result<(), String> {
    if labels.len() > MAX_LABELS {
        return Err(format!("at most {MAX_LABELS} labels"));
    }
    for (key, value) in labels {
        let edge_ok =
            |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
        let body_ok = key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._/-".contains(c));
        if key.len() > MAX_LABEL_KEY
            || !body_ok
            || !edge_ok(key.chars().next())
            || !edge_ok(key.chars().last())
        {
            return Err(format!("label key `{key}` is not allowed"));
        }
        if value.chars().count() > MAX_LABEL_VALUE {
            return Err(format!(
                "label `{key}` is longer than {MAX_LABEL_VALUE} characters"
            ));
        }
    }
    Ok(())
}

/// The first port of the range that no device holds and nothing listens on now.
pub fn free_adb_port(held: &[u16]) -> Option<u16> {
    ADB_PORTS.clone().find(|port| {
        !held.contains(port) && TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(check_name("Phone 1").is_ok());
        assert!(check_name("Телефон").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name(" Phone").is_err());
        assert!(check_name("a\tb").is_err());
        assert!(check_name(&"x".repeat(65)).is_err());
        assert!(same_name("Phone 1", "phone 1"));
    }

    #[test]
    fn labels() {
        let ok: Labels = [("luzarix.engine/workflow".to_string(), "w1".to_string())].into();
        assert!(check_labels(&ok).is_ok());
        let bad: Labels = [("Team".to_string(), "qa".to_string())].into();
        assert!(check_labels(&bad).is_err());
        let edge: Labels = [("team-".to_string(), "qa".to_string())].into();
        assert!(check_labels(&edge).is_err());
    }

    #[test]
    fn ports_skip_held_ones() {
        let first = *ADB_PORTS.start();
        let port = free_adb_port(&[first]).unwrap();
        assert!(port > first && ADB_PORTS.contains(&port));
    }
}
