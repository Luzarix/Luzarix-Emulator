// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `docs/recipe.schema.json` is generated from the types and must stay in sync with them; the example recipe can be built.
//!
//! Regenerate: set `LUZ_WRITE_SCHEMAS=1` and run `cargo test -p luz-layers --test schema`.

use std::path::PathBuf;

use luz_layers::recipe::{Facts, Source, schema_text};

fn docs() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../docs")
}

#[test]
fn checked_in_schema_matches_the_types() {
    let generated = schema_text();
    let path = docs().join("recipe.schema.json");
    if std::env::var_os("LUZ_WRITE_SCHEMAS").is_some() {
        std::fs::write(&path, &generated).expect("write docs/recipe.schema.json");
    }
    let checked_in = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        checked_in == generated,
        "docs/recipe.schema.json is out of date: run `LUZ_WRITE_SCHEMAS=1 cargo test -p luz-layers --test schema`"
    );
}

#[test]
fn the_example_can_be_built() {
    let source = Source::open(&docs().join("examples/recipe")).expect("the example is a recipe");
    let facts = Facts {
        arch: "x86_64".into(),
        ..Facts::default()
    };
    let plan = source.plan(&facts);
    assert_eq!(plan.problems, []);
    assert_eq!((plan.file_count(), plan.apps.len()), (2, 0));
}
