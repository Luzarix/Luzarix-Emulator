// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Device ids (random UUIDs, version 4) and the clock of the records.

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

/// A new random UUID (`6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35`).
pub fn random_device_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
}

/// A random index below `count` (0 when `count` is 0).
pub fn random_below(count: usize) -> usize {
    let mut bytes = [0u8; 8];
    if count == 0 || getrandom::fill(&mut bytes).is_err() {
        return 0;
    }
    (u64::from_le_bytes(bytes) % count as u64) as usize
}

/// Whether `text` is a UUID in the lower-case hyphenated form.
pub fn is_device_id(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_digit() || ('a'..='f').contains(&c),
        })
}

/// Unix time in milliseconds.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_version_4_and_differ() {
        let a = random_device_id().unwrap();
        let b = random_device_id().unwrap();
        assert!(is_device_id(&a) && is_device_id(&b) && a != b);
        assert_eq!(&a[14..15], "4");
        assert!(matches!(&a[19..20], "8" | "9" | "a" | "b"));
        assert!(!is_device_id("Phone 1"));
    }
}
