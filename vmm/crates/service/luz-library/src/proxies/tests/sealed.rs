// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Passwords and rotation links in the list, sealed by Windows.

use luz_control::protocol::types::net::ProxyKind;

use super::*;

const LINK: &str = "https://provider.example/rotate?key=k3y";

#[test]
fn secrets_are_sealed_and_open_again() {
    let dir = folder("sealed");
    let proxies = Proxies::load(dir.clone());
    let with = address("socks5://user:hunter2@h:1080");
    let entry = proxies.add(&with, None, Some(LINK)).unwrap();
    let kept = text(&dir);
    assert!(
        !kept.contains("hunter2") && !kept.contains("k3y") && kept.contains("user"),
        "{kept}"
    );
    let read = Proxies::load(dir.clone()).get(entry.id()).unwrap();
    assert_eq!(read.address().unwrap(), with);
    assert_eq!(read.rotate_url().unwrap().as_deref(), Some(LINK));
    let info = read.info(vec!["d".into()]);
    assert!(info.has_password && info.can_rotate && info.problem.is_none());
    assert_eq!((info.kind, info.devices.len()), (ProxyKind::Socks5, 1));
    let shown = format!("{info:?} {read:?}");
    assert!(!shown.contains("hunter2") && !shown.contains("k3y"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_list_from_elsewhere_stays_readable_but_for_its_secrets() {
    let dir = folder("elsewhere");
    let proxies = Proxies::load(dir.clone());
    let entry = proxies
        .add(&address("socks5://user:hunter2@h:1080"), None, None)
        .unwrap();
    let mut kept: serde_json::Value = serde_json::from_str(&text(&dir)).unwrap();
    kept["proxies"][0]["password"] = "01000000d08c9ddf0115d1118c7a00c04fc297eb".into();
    fs::write(dir.join("proxies.json"), kept.to_string()).unwrap();
    let proxies = Proxies::load(dir.clone());
    let foreign = proxies.get(entry.id()).unwrap();
    let info = foreign.info(vec![]);
    assert!(info.has_password && info.problem.unwrap().contains("another computer"));
    assert_eq!(
        foreign.address().unwrap_err().data.kind,
        ErrorKind::Resource
    );
    // Its password entered again.
    let change = |url: &str| Change {
        address: Some(address(url)),
        ..Change::default()
    };
    let (still, moved) = foreign.changed(change("socks5://user@h:1080")).unwrap();
    assert!(!moved && still.info(vec![]).problem.is_some());
    let (whole, moved) = foreign
        .changed(change("socks5://user:again@h:1080"))
        .unwrap();
    assert!(moved && whole.info(vec![]).problem.is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_password_stays_with_its_host_and_user() {
    let dir = folder("password");
    let proxies = Proxies::load(dir.clone());
    let entry = proxies
        .add(&address("http://user:old@h:80"), None, Some(LINK))
        .unwrap();
    let change = |url: &str| {
        let change = Change {
            address: Some(address(url)),
            ..Change::default()
        };
        let (changed, moved) = entry.changed(change).unwrap();
        (changed.address().unwrap().url(), moved)
    };
    assert_eq!(
        change("http://user@h:80"),
        ("http://user:old@h:80".into(), false)
    );
    assert_eq!(
        change("http://user:old@h:80"),
        ("http://user:old@h:80".into(), false)
    );
    assert_eq!(
        change("http://user@h:81"),
        ("http://user:old@h:81".into(), true)
    );
    assert_eq!(
        change("http://user:next@h:80"),
        ("http://user:next@h:80".into(), true)
    );
    assert_eq!(
        change("http://other@h:80"),
        ("http://other@h:80".into(), true)
    );
    assert_eq!(change("http://h:80"), ("http://h:80".into(), true));
    // Whoever may change the list must not learn a password by sending it to a host of their own.
    assert_eq!(
        change("http://user@elsewhere:80"),
        ("http://user@elsewhere:80".into(), true)
    );
    let away = Change {
        rotate_url: Some(None),
        ..Change::default()
    };
    assert!(!entry.changed(away).unwrap().0.info(vec![]).can_rotate);
    fs::remove_dir_all(dir).unwrap();
}

/// Some providers keep the session, and so the exit address, in the password.
#[test]
fn another_password_is_another_proxy() {
    let dir = folder("sessions");
    let proxies = Proxies::load(dir.clone());
    let sessions = ["one", "two", "three", "two"]
        .map(|session| address(&format!("socks5://user:{session}@h:1080")));
    let taken = proxies.import(&sessions).unwrap();
    let [
        Taken::Added(_),
        Taken::Added(second),
        Taken::Added(_),
        Taken::Listed(id),
    ] = &taken[..]
    else {
        panic!("{taken:?}");
    };
    assert_eq!(id, second.id());
    let again = proxies.import(&sessions[..3]).unwrap();
    assert!(again.iter().all(|taken| matches!(taken, Taken::Listed(_))));
    let refused = proxies.add(&sessions[1], None, None).unwrap_err();
    assert_eq!(refused.data.detail.as_deref(), Some(second.id()));
    assert_eq!(proxies.list().unwrap().len(), 3);
    // Without the password it is none of them.
    assert!(
        proxies
            .add(&address("socks5://user@h:1080"), None, None)
            .is_ok()
    );

    // Sealed elsewhere: it is not known to be the same, so the person can give it again.
    let mut file: serde_json::Value = serde_json::from_str(&text(&dir)).unwrap();
    for entry in file["proxies"].as_array_mut().unwrap() {
        if entry.get("password").is_some() {
            entry["password"] = "0100".into();
        }
    }
    fs::write(dir.join("proxies.json"), file.to_string()).unwrap();
    let moved = Proxies::load(dir.clone());
    let taken = moved.import(&sessions[..3]).unwrap();
    assert!(taken.iter().all(|taken| matches!(taken, Taken::Added(_))));
    fs::remove_dir_all(dir).unwrap();
}
