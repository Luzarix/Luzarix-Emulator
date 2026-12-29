// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
use super::*;

const HOST: Host = Host {
    os: HostOs::Windows,
    arch: Arch::X86_64,
};

fn item(kind: PackKind, version: &str, requires: Option<&str>) -> CatalogItem {
    CatalogItem {
        kind,
        id: format!("{kind:?}"),
        version: version.into(),
        description: String::new(),
        os: (kind == PackKind::Runtime).then_some(HostOs::Windows),
        arch: Arch::X86_64,
        android: None,
        api_level: (kind == PackKind::Image).then_some(37),
        requires_runtime: requires.map(Into::into),
        size_bytes: 2,
        download_bytes: 1,
        installed: false,
    }
}

fn catalog() -> Vec<CatalogItem> {
    vec![
        item(PackKind::Image, "2026.12.1", Some("0.1.0")),
        item(PackKind::Image, "2027.1.1", Some("0.2.0")),
        item(PackKind::Runtime, "0.1.0", None),
        item(PackKind::Runtime, "0.1.0-rc.1", None),
    ]
}

fn versions(choice: &Choice) -> Vec<&str> {
    choice
        .items
        .iter()
        .map(|item| item.version.as_str())
        .collect()
}

#[test]
fn the_runtime_comes_first_and_the_image_must_be_content_with_it() {
    let choice = choose(&catalog(), &Installed::default(), HOST);
    assert_eq!(versions(&choice), ["0.1.0", "2026.12.1"]);
    assert!(choice.problems.is_empty());
}

#[test]
fn only_the_missing_part_is_chosen() {
    let with_runtime = Installed {
        runtime_in_use: true,
        runtime_version: Some("0.2.0".into()),
        ..Installed::default()
    };
    assert_eq!(
        versions(&choose(&catalog(), &with_runtime, HOST)),
        ["2027.1.1"]
    );
    let with_image = Installed {
        images: 1,
        ..Installed::default()
    };
    assert_eq!(versions(&choose(&catalog(), &with_image, HOST)), ["0.1.0"]);
    let development = Installed {
        runtime_in_use: true,
        ..Installed::default()
    };
    assert_eq!(
        versions(&choose(&catalog(), &development, HOST)),
        ["2027.1.1"]
    );
}

#[test]
fn what_the_release_lacks_is_said() {
    let old = Installed {
        runtime_in_use: true,
        runtime_version: Some("0.0.9".into()),
        ..Installed::default()
    };
    let choice = choose(&catalog(), &old, HOST);
    assert!(choice.items.is_empty());
    assert_eq!(choice.problems.len(), 1);
    let arm = Host {
        os: HostOs::Macos,
        arch: Arch::Arm64,
    };
    assert_eq!(
        choose(&catalog(), &Installed::default(), arm)
            .problems
            .len(),
        2
    );
}
