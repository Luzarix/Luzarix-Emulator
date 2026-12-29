// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a computer misses and which catalog items get it: the runtime pack first, then the newest image whose
//! `requires_runtime` that runtime meets.

use std::cmp::Ordering;

use luz_api::types::catalog::{CatalogItem, PackKind};
use luz_api::types::common::Arch;
use luz_api::types::session::HostOs;

/// What is installed now.
#[derive(Debug, Clone, Default)]
pub struct Installed {
    /// The service has a runtime pack to start devices with (installed, named or a development build).
    pub runtime_in_use: bool,
    /// Its version; a folder without `pack.json` has none.
    pub runtime_version: Option<String>,
    pub images: usize,
}

impl Installed {
    pub fn needs_runtime(&self) -> bool {
        !self.runtime_in_use
    }

    pub fn needs_image(&self) -> bool {
        self.images == 0
    }
}

/// This computer as catalog items name it.
#[derive(Debug, Clone, Copy)]
pub struct Host {
    pub os: HostOs,
    pub arch: Arch,
}

impl Host {
    pub fn current() -> Host {
        Host {
            os: if cfg!(windows) {
                HostOs::Windows
            } else {
                HostOs::Macos
            },
            arch: if cfg!(target_arch = "aarch64") {
                Arch::Arm64
            } else {
                Arch::X86_64
            },
        }
    }
}

/// The items to pull, in their order, and why something missing cannot be got.
#[derive(Debug, Default)]
pub struct Choice {
    pub items: Vec<CatalogItem>,
    pub problems: Vec<String>,
}

pub fn choose(catalog: &[CatalogItem], installed: &Installed, host: Host) -> Choice {
    let mut choice = Choice::default();
    let mut runtime = installed.runtime_version.clone();
    if installed.needs_runtime() {
        let pack = catalog
            .iter()
            .filter(|item| {
                item.kind == PackKind::Runtime && item.os == Some(host.os) && item.arch == host.arch
            })
            .max_by(|a, b| compare_versions(&a.version, &b.version));
        match pack {
            Some(pack) => {
                runtime = Some(pack.version.clone());
                choice.items.push(pack.clone());
            }
            None => choice
                .problems
                .push("The release has no runtime pack for this computer.".into()),
        }
    }
    if installed.needs_image() {
        choose_image(catalog, runtime.as_deref(), installed, host, &mut choice);
    }
    choice
}

/// `runtime`: the version images must be content with; `None` when there is none or it has no version.
fn choose_image(
    catalog: &[CatalogItem],
    runtime: Option<&str>,
    installed: &Installed,
    host: Host,
    choice: &mut Choice,
) {
    let met = |item: &&CatalogItem| match (&item.requires_runtime, runtime) {
        (None, _) => true,
        (Some(required), Some(version)) => compare_versions(version, required) != Ordering::Less,
        (Some(_), None) => installed.runtime_in_use,
    };
    let image = catalog
        .iter()
        .filter(|item| item.kind == PackKind::Image && item.arch == host.arch)
        .filter(met)
        .max_by(|a, b| {
            a.api_level
                .cmp(&b.api_level)
                .then_with(|| compare_versions(&a.version, &b.version))
        });
    match image {
        Some(image) => choice.items.push(image.clone()),
        None => choice.problems.push(
            "The release has no Android image that works with this computer's runtime.".into(),
        ),
    }
}

/// Pack versions as dotted numbers (`docs/packs.md`); a `-suffix` sorts before the plain version.
fn compare_versions(a: &str, b: &str) -> Ordering {
    fn split(version: &str) -> (Vec<u64>, bool, &str) {
        let (numbers, suffix) = version.split_once('-').unwrap_or((version, ""));
        let numbers = numbers
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect();
        (numbers, suffix.is_empty(), suffix)
    }
    split(a).cmp(&split(b))
}

#[cfg(test)]
mod tests;
