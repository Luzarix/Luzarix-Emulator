// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The list on the disk: what is written, what cannot be read, what changes and what stays. Sealing is Windows' only.

use std::fs;
use std::path::{Path, PathBuf};

use luz_api::types::proxies::ProxyCheck;
use luz_config::network::ProxyUrl;

use super::*;

#[cfg(windows)]
mod sealed;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("luz-proxies-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn address(url: &str) -> ProxyAddress {
    ProxyAddress::from_url(&ProxyUrl(url.into())).unwrap()
}

fn text(folder: &Path) -> String {
    fs::read_to_string(folder.join("proxies.json")).unwrap()
}

fn check() -> ProxyCheck {
    ProxyCheck {
        ok: true,
        checked_at_ms: 7,
        latency_ms: Some(80),
        exit_ip: Some("203.0.113.9".into()),
        country: Some("NL".into()),
        city: None,
        time_zone: None,
        location: None,
        network: None,
        system: None,
        exit_lasts_s: None,
        udp: false,
        error: None,
    }
}

#[test]
fn a_damaged_or_later_list_is_said_and_never_written_over() {
    let dir = folder("damaged");
    fs::create_dir_all(&dir).unwrap();
    for (content, words) in [
        ("{\"format\":1,\"proxies\":[{\"id\":", "EOF"),
        (
            "{\"format\":2,\"list\":{}}",
            "a later version wrote it (format 2)",
        ),
        ("", "EOF"),
    ] {
        fs::write(dir.join("proxies.json"), content).unwrap();
        let proxies = Proxies::load(dir.clone());
        let refused = proxies.list().unwrap_err();
        assert_eq!(refused.data.kind, ErrorKind::Resource);
        let detail = refused.data.detail.unwrap_or_default();
        assert!(
            detail.contains(words) && detail.contains("proxies.json"),
            "{detail}"
        );
        assert!(proxies.add(&address("http://h:1"), None, None).is_err());
        assert!(proxies.import(&[address("http://h:1")]).is_err());
        assert!(proxies.get("x").is_err() && proxies.delete("x").is_err());
        assert_eq!(text(&dir), content);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn proxies_without_secrets_are_kept_in_order() {
    let dir = folder("order");
    let proxies = Proxies::load(dir.clone());
    assert_eq!(proxies.list().unwrap(), []);
    assert!(!dir.exists(), "an empty list writes nothing");
    let first = proxies.add(&address("http://b.example:80"), Some("B".into()), None);
    let first = first.unwrap();
    let taken = proxies.import(
        &[
            "http://a.example:80",
            "http://b.example:80",
            "socks5://b.example:80",
        ]
        .map(address),
    );
    let taken = taken.unwrap();
    assert!(
        matches!(&taken[..], [Taken::Added(_), Taken::Listed(id), Taken::Added(_)] if id == first.id())
    );
    let again = proxies
        .add(&address("http://b.example:80"), None, None)
        .unwrap_err();
    assert_eq!(
        (again.data.kind, again.data.detail.as_deref()),
        (ErrorKind::Conflict, Some(first.id()))
    );
    let labels = |list: Vec<Entry>| list.iter().map(Entry::label).collect::<Vec<_>>();
    let expected = ["B", "a.example:80", "b.example:80"];
    assert_eq!(labels(proxies.list().unwrap()), expected);
    let read = Proxies::load(dir.clone());
    assert_eq!(read.list().unwrap(), proxies.list().unwrap());
    read.delete(first.id()).unwrap();
    assert_eq!(
        read.get(first.id()).unwrap_err().data.kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        labels(Proxies::load(dir.clone()).list().unwrap()),
        expected[1..]
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_list_has_an_end() {
    let dir = folder("full");
    let proxies = Proxies::load(dir.clone());
    let many: Vec<_> = (0..=MAX_PROXIES)
        .map(|n| address(&format!("http://h{n}:80")))
        .collect();
    let taken = proxies.import(&many).unwrap();
    assert_eq!(taken.last(), Some(&Taken::Full));
    assert_eq!(proxies.list().unwrap().len(), MAX_PROXIES);
    let refused = proxies.add(&address("http://one-more:80"), None, None);
    assert_eq!(refused.unwrap_err().data.kind, ErrorKind::Resource);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_check_belongs_to_the_address_it_was_made_for() {
    let dir = folder("check");
    let proxies = Proxies::load(dir.clone());
    let entry = proxies.add(&address("http://h:80"), None, None).unwrap();
    assert!(
        proxies
            .note_check(&entry, &entry.followed(check(), true))
            .unwrap()
    );
    let checked = proxies.get(entry.id()).unwrap();
    assert_eq!(checked.info(vec![]).last_check, Some(check()));
    let named = Change {
        name: Some(Some("N".into())),
        address: Some(address("http://h:80")),
        ..Change::default()
    };
    let (named, moved) = checked.changed(named).unwrap();
    assert!(!moved && named.info(vec![]).last_check.is_some());
    let elsewhere = Change {
        address: Some(address("http://h:81")),
        ..Change::default()
    };
    let (elsewhere, moved) = named.changed(elsewhere).unwrap();
    assert!(moved && elsewhere.info(vec![]).last_check.is_none());
    assert_eq!(elsewhere.label(), "N");
    proxies.put(elsewhere).unwrap();
    // The answer of a check that began before.
    assert!(
        !proxies
            .note_check(&entry, &entry.followed(check(), true))
            .unwrap()
    );
    assert_eq!(
        proxies.get(entry.id()).unwrap().info(vec![]).last_check,
        None
    );
    fs::remove_dir_all(dir).unwrap();
}
