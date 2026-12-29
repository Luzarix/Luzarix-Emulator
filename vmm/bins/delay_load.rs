// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Build script of `luzd` and `luzvm`: libraries that not every Windows has are loaded when they are first used, not at
//! the start. Without them the program still starts and can say what the computer lacks.
//!
//! - `winhvplatform.dll` comes with the optional feature "Windows Hypervisor Platform", which the first run offers to
//!   switch on (`luz_hypervisor_whp::hypervisor_present` looks for it).
//! - `mf*.dll` is Media Foundation, which Windows N has not (`luz_platform::media::check` looks for it).

const LIBRARIES: [&str; 4] = [
    "winhvplatform.dll",
    "mf.dll",
    "mfplat.dll",
    "mfreadwrite.dll",
];

fn main() {
    println!("cargo:rerun-if-changed=../delay_load.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    for library in LIBRARIES {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
    // A program that uses only some of them.
    println!("cargo:rustc-link-arg-bins=/IGNORE:4199");
}
