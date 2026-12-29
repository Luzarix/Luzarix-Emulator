// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device <d> diagnose` through the real service with a runtime without VMs.
#![cfg(windows)]

mod common;

use std::path::Path;

use common::{json, luzctl, service};

#[test]
fn a_bundle_is_shown_and_copied() {
    let setup = service("diagnose");
    let create = "devices create Phone --image android-17-x86_64-luz";
    assert_eq!(luzctl(&setup, create).0, 0);

    let made = json(&setup, "device Phone diagnose");
    let kept = Path::new(made["path"].as_str().unwrap());
    assert_eq!(kept.parent(), Some(&*setup.root.join("data/diagnostics")));

    let out = setup.root.join("for the support");
    let out = out.to_str().unwrap().replace(' ', "-");
    let (code, text) = luzctl(
        &setup,
        &format!("device Phone diagnose --memory --trace 1 --out {out}"),
    );
    assert_eq!(code, 0, "{text}");
    let copies = std::fs::read_dir(&out).unwrap().count();
    assert_eq!(copies, 1);
    assert!(text.starts_with(&out), "{text}");
    assert!(text.contains("\n  versions.json "), "{text}");
    let left_out = "\nleft out:\n  trace: the device is not running";
    assert!(text.ends_with(left_out), "{text}");

    assert_eq!(luzctl(&setup, "device Nobody diagnose").0, 4);
    assert_eq!(luzctl(&setup, "device Phone diagnose --trace 61").0, 2);
    assert_eq!(luzctl(&setup, "device Phone diagnose --out").0, 2);
    assert_eq!(luzctl(&setup, "device Phone diagnose now").0, 2);
}
