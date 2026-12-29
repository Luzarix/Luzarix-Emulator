// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Linux bootconfig appended to the initramfs (`androidboot.*`), as `rom/pipeline/luzrom/bootconfig.py`.
//!
//! Layout (Documentation/admin-guide/bootconfig.rst): the `key = "value"` text padded with NUL to 4 bytes, its
//! size (le32), its checksum (le32, byte sum) and the magic `#BOOTCONFIG\n`.

use std::collections::BTreeMap;

pub const MAGIC: &[u8] = b"#BOOTCONFIG\n";

/// `key = "value"` lines in key order.
pub fn render(params: &BTreeMap<String, String>) -> Vec<u8> {
    params
        .iter()
        .map(|(key, value)| format!("{key} = \"{value}\"\n"))
        .collect::<String>()
        .into_bytes()
}

/// Reads `key=value` or `key = "value"` lines (the vendor_boot bootconfig section).
pub fn parse(text: &str) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        params.insert(key.trim().into(), value.trim().trim_matches('"').into());
    }
    params
}

/// The bytes to append to an initrd.
pub fn trailer(params: &BTreeMap<String, String>) -> Vec<u8> {
    let mut data = render(params);
    data.push(0);
    while !data.len().is_multiple_of(4) {
        data.push(0);
    }
    let checksum = data
        .iter()
        .fold(0u32, |sum, byte| sum.wrapping_add(u32::from(*byte)));
    let size = u32::try_from(data.len()).unwrap_or(u32::MAX);
    data.extend_from_slice(&size.to_le_bytes());
    data.extend_from_slice(&checksum.to_le_bytes());
    data.extend_from_slice(MAGIC);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_forms_and_renders_sorted() {
        let params = parse("# c\nb=2\n a = \"x y\"\nnoequals\n");
        assert_eq!(render(&params), b"a = \"x y\"\nb = \"2\"\n");
        let tail = trailer(&params);
        assert!(tail.ends_with(MAGIC));
        let body = tail.len() - MAGIC.len() - 8;
        assert_eq!(body % 4, 0);
        assert_eq!(
            &tail[body..body + 4],
            &u32::try_from(body).unwrap().to_le_bytes()
        );
    }
}
