// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `docs/config.schema.json` is generated from the types and must stay in sync with them;
//! the examples in `docs/examples/config-*.json` parse into the types.
//!
//! Regenerate: set `LUZ_WRITE_SCHEMAS=1` and run `cargo test -p luz-config --test schema`.

use std::path::PathBuf;

use luz_config::config::DeviceConfig;
use luz_config::config_schema_text;

fn docs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../docs")
}

#[test]
fn checked_in_schema_matches_the_types() {
    let generated = config_schema_text();
    let path = docs().join("config.schema.json");
    if std::env::var_os("LUZ_WRITE_SCHEMAS").is_some() {
        std::fs::write(&path, &generated).expect("write docs/config.schema.json");
    }
    let checked_in = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        checked_in == generated,
        "docs/config.schema.json is out of date: run `LUZ_WRITE_SCHEMAS=1 cargo test -p luz-config --test schema`"
    );
}

#[test]
fn examples_parse_into_the_types() {
    let mut count = 0;
    for entry in std::fs::read_dir(docs().join("examples")).expect("docs/examples") {
        let path = entry.expect("entry").path();
        let name = path
            .file_name()
            .expect("name")
            .to_string_lossy()
            .to_string();
        if !(name.starts_with("config-") && name.ends_with(".json")) {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("readable example");
        let config: DeviceConfig = serde_json::from_str(&text).expect("example parses");
        assert!(
            ["1.0", "1.1", "1.4"].contains(&config.luz_config.as_str()),
            "{name}"
        );
        count += 1;
    }
    assert!(count >= 2, "expected config examples");
}
