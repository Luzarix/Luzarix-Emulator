// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `device <d> install|put` through the real service with a runtime without VMs.
#![cfg(windows)]

mod common;

use common::{luzctl, service};

#[test]
fn a_running_device_takes_apps_and_files() {
    let setup = service("transfer");
    let create = "devices create Phone --image android-17-x86_64-luz";
    assert_eq!(luzctl(&setup, create).0, 0);
    let (code, text) = luzctl(&setup, "device Phone put notes.txt");
    assert_eq!(code, 7, "a stopped device: {text}");
    assert_eq!(luzctl(&setup, "device Nobody put notes.txt").0, 4);
    assert_eq!(luzctl(&setup, "devices start Phone --wait").0, 0);

    let (code, text) = luzctl(&setup, "device Phone install app.apk");
    assert_eq!(
        (code, &*text),
        (0, "installed"),
        "the fake device says nothing"
    );
    let (code, text) = luzctl(&setup, "--json device Phone put a.txt b.txt");
    assert_eq!(code, 0, "{text}");
    assert_eq!(text.matches("{}").count(), 2, "{text}");

    assert_eq!(luzctl(&setup, "device Phone install a.txt").0, 2);
    assert_eq!(luzctl(&setup, "device Phone install a.xapk").0, 8);
    assert_eq!(luzctl(&setup, "device Phone install").0, 2);
    assert_eq!(luzctl(&setup, "devices stop Phone").0, 0);
}
