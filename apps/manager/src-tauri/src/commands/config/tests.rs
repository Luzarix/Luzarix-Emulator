// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
use std::path::PathBuf;

use super::*;

#[test]
fn a_saved_file_is_a_luz_json() {
    for (typed, saved) in [
        ("Phone 1.luz.json", "Phone 1.luz.json"),
        ("Phone 1.json", "Phone 1.luz.json"),
        ("Phone 1.luz", "Phone 1.luz.json"),
        ("Phone 1", "Phone 1.luz.json"),
    ] {
        assert_eq!(with_extension(PathBuf::from(typed)), PathBuf::from(saved));
    }
}

#[test]
fn a_loaded_file_is_limited_and_has_no_byte_order_mark() {
    let path = std::env::temp_dir().join(format!("luz-config-{}.json", std::process::id()));
    fs::write(&path, "\u{feff}{}").unwrap();
    assert_eq!(read_limited(&path).unwrap(), "{}");
    fs::write(&path, vec![b' '; FILE_LIMIT as usize + 1]).unwrap();
    assert!(read_limited(&path).is_err());
    fs::remove_file(&path).unwrap();
}
