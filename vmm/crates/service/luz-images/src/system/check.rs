// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whether a system image can start over the vendor part of the base, in seconds and with nothing written. Each refusal
//! is one sentence with the value found and the value needed.

use super::facts::{Props, Release, Vendor, text};
use crate::files::{Files, Kind};

const ELF: &[u8] = b"\x7fELF";
/// `e_machine`.
const X86_64: u16 = 62;

/// A system image that fits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    pub release: Release,
    pub build: String,
    /// Android of this build gives root to `adb` and the console.
    pub debuggable: bool,
    /// Whether it brings its own `product` and `system_ext`, as a Generic System Image does.
    pub product: bool,
    pub system_ext: bool,
}

fn machine(head: &[u8]) -> String {
    let code = head
        .get(18..20)
        .filter(|_| head.starts_with(ELF))
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    match code {
        X86_64 => "x86_64".into(),
        3 => "x86".into(),
        40 => "arm".into(),
        183 => "arm64".into(),
        243 => "riscv64".into(),
        _ => "an unknown processor".into(),
    }
}

/// Reads and checks the system image in `files`; `mounts`: the partitions of the base that Android mounts beside it.
pub fn check(files: &mut Files, vendor: &Vendor, mounts: &[String]) -> Result<System, String> {
    let missing = "no /system/build.prop: this is not a system partition with Android's root in it";
    let props = Props::of(&text(files, "system/build.prop")?.ok_or(missing)?);
    let init = files.start("system/bin/init", 20);
    let init = init.map_err(|e| format!("/system/bin/init: {e}"))?;
    let machine = machine(&init.unwrap_or_default());
    if machine != "x86_64" {
        return Err(format!(
            "the system is for {machine}, the board needs x86_64"
        ));
    }
    let release = Release::of(&props, "system");
    let release = release.ok_or("/system/build.prop does not state the version of Android")?;
    crate::refuse_old(&release.android, release.api_level)?;
    if release.api_level < vendor.release.api_level {
        return Err(format!(
            "the system is Android {} (API level {}), the vendor part of the base needs Android {} (API level {}) or \
             later",
            release.android, release.api_level, vendor.release.android, vendor.release.api_level
        ));
    }
    interface(files, vendor)?;
    folders(files, mounts)?;
    let own = |files: &mut Files, name: &str| {
        let found = files.look(&format!("system/{name}"));
        found
            .map(|kind| kind == Some(Kind::Folder))
            .map_err(|e| format!("/system/{name}: {e}"))
    };
    Ok(System {
        release,
        build: props
            .first(&["ro.system.build.id", "ro.build.id"])
            .unwrap_or("unknown")
            .into(),
        debuggable: props.first(&["ro.debuggable"]) == Some("1"),
        product: own(files, "product")?,
        system_ext: own(files, "system_ext")?,
    })
}

/// Android compiles the SELinux rules of both parts at its start and stops without the ones for this vendor; the matrix
/// says that the system still works with interfaces of that level.
fn interface(files: &mut Files, vendor: &Vendor) -> Result<(), String> {
    let needed = [
        (
            "system/etc/selinux/mapping",
            "",
            vendor.policy.as_str(),
            ".cil",
            "SELinux rules for vendor parts",
        ),
        (
            "system/etc/vintf",
            "compatibility_matrix.",
            vendor.level.as_str(),
            ".xml",
            "vendor interfaces",
        ),
    ];
    for (folder, before, version, after, what) in needed {
        let names = files.list(folder).map_err(|e| format!("/{folder}: {e}"))?;
        let versions = names
            .iter()
            .filter_map(|(name, _)| name.strip_prefix(before)?.strip_suffix(after))
            .filter(|name| name.starts_with(|c: char| c.is_ascii_digit()))
            .filter(|name| !name.ends_with(".compat"));
        let mut versions: Vec<&str> = versions.collect();
        if !versions.contains(&version) {
            versions.sort_unstable();
            versions.truncate(20);
            let found = match versions.is_empty() {
                true => "none".into(),
                false => versions.join(", "),
            };
            return Err(format!(
                "the system has {what} of {found}, the base needs {version}"
            ));
        }
    }
    Ok(())
}

/// The root is read-only: a partition without its folder there cannot be mounted, and Android's start ends.
fn folders(files: &mut Files, mounts: &[String]) -> Result<(), String> {
    let root = files.list("").map_err(|e| format!("/: {e}"))?;
    let missing: Vec<String> = mounts
        .iter()
        .filter(|mount| !root.iter().any(|(name, _)| name == *mount))
        .map(|mount| format!("/{mount}"))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the system has no place for {} of the base",
            missing.join(", ")
        ))
    }
}
