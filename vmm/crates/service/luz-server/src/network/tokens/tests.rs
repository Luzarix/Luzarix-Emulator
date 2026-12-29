// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::net::{Ipv4Addr, TcpListener, TcpStream};

use serde_json::json;

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn make(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("luz-tokens-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        Folder(dir)
    }

    fn text(&self) -> String {
        fs::read_to_string(self.0.join(FOLDER).join(FILE)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The params of `access.add` with this name alone.
fn named(name: &str) -> TokenRequest {
    TokenRequest {
        name: TokenName(name.into()),
        rights: None,
        devices: None,
    }
}

fn link() -> Arc<Link> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    Link::new(&TcpStream::connect(listener.local_addr().unwrap()).unwrap()).unwrap()
}

#[test]
fn a_token_works_until_it_is_removed() {
    let folder = Folder::make("life");
    let tokens = Tokens::load(&folder.0);
    let laptop = tokens.add(&named("laptop")).unwrap();
    let server = tokens.add(&named("server")).unwrap();
    assert!(laptop.token.len() == 68 && laptop.token != server.token);
    assert!(
        !folder.text().contains(&laptop.token[4..]),
        "only its hash is kept"
    );

    // As after a restart of the service.
    let tokens = Tokens::load(&folder.0);
    let (one, two) = (link(), link());
    let signed = tokens.sign_in(&laptop.token, &one).unwrap();
    let other = tokens.sign_in(&server.token, &two).unwrap();
    assert_eq!(
        (signed.name.as_str(), other.name.as_str()),
        ("laptop", "server")
    );
    let listed = tokens.list();
    assert_eq!((listed[0].connections, listed[1].connections), (1, 1));
    assert!(listed[0].last_used_at_ms.is_some());
    for wrong in [
        "",
        "luz_",
        &laptop.token[..67],
        &laptop.token.to_uppercase(),
    ] {
        assert!(tokens.sign_in(wrong, &one).is_none(), "{wrong}");
    }

    tokens.remove("LAPTOP").unwrap();
    assert!(one.ended() && !two.ended());
    assert!(tokens.sign_in(&laptop.token, &one).is_none());
    assert_eq!(
        tokens.remove("laptop").unwrap_err().data.kind,
        ErrorKind::NotFound
    );
    drop((signed, other));
    assert_eq!(tokens.list()[0].connections, 0);
    assert!(
        Tokens::load(&folder.0)
            .sign_in(&laptop.token, &one)
            .is_none()
    );
}

#[test]
fn names_are_plain_and_unique() {
    let folder = Folder::make("names");
    let tokens = Tokens::load(&folder.0);
    tokens.add(&named("laptop")).unwrap();
    assert_eq!(
        tokens.add(&named("Laptop")).unwrap_err().data.kind,
        ErrorKind::Conflict
    );
    for name in ["", "-x", "a b", "a\nb", &"x".repeat(65)] {
        let failure = tokens.add(&named(name)).unwrap_err();
        assert_eq!(failure.data.kind, ErrorKind::InvalidParams, "{name}");
    }
    for n in 1..MAX_TOKENS {
        tokens.add(&named(&format!("t{n}"))).unwrap();
    }
    assert_eq!(
        tokens.add(&named("more")).unwrap_err().data.kind,
        ErrorKind::Resource
    );
}

#[test]
fn a_damaged_file_lets_nobody_in_and_stays() {
    let folder = Folder::make("damaged");
    let token = Tokens::load(&folder.0).add(&named("laptop")).unwrap().token;
    for text in [
        "{",
        r#"{"tokens":[{"name":"a","sha256":"00","created_at_ms":1}]}"#,
    ] {
        fs::write(folder.0.join(FOLDER).join(FILE), text).unwrap();
        let tokens = Tokens::load(&folder.0);
        assert!(tokens.check().is_err());
        assert!(tokens.sign_in(&token, &link()).is_none());
        assert_eq!(
            tokens.add(&named("other")).unwrap_err().data.kind,
            ErrorKind::Resource
        );
        assert_eq!(folder.text(), text);
    }
}

#[test]
fn a_token_keeps_its_level_and_its_devices() {
    let folder = Folder::make("rights");
    let tokens = Tokens::load(&folder.0);
    let asked = |name: &str, rights: Option<Rights>, devices: Option<&[&str]>| TokenRequest {
        rights,
        devices: devices.map(|ids| ids.iter().map(ToString::to_string).collect()),
        ..named(name)
    };
    let all = tokens.add(&named("all")).unwrap();
    assert_eq!((all.rights, all.devices), (Rights::Manage, None));
    let twice: &[&str] = &["b", "a", "b"];
    let wall = tokens
        .add(&asked("wall", Some(Rights::View), Some(twice)))
        .unwrap();
    let ids = Some(vec!["a".to_string(), "b".to_string()]);
    assert_eq!((wall.rights, &wall.devices), (Rights::View, &ids));
    for (rights, devices) in [
        (None, Some(twice)),
        (Some(Rights::Manage), Some(twice)),
        (Some(Rights::View), Some(&[][..])),
        (Some(Rights::View), Some(&["a"; 257][..])),
    ] {
        let failure = tokens.add(&asked("wrong", rights, devices)).unwrap_err();
        assert_eq!(failure.data.kind, ErrorKind::InvalidParams);
    }

    let tokens = Tokens::load(&folder.0);
    let signed = tokens.sign_in(&wall.token, &link()).unwrap();
    assert_eq!(
        (signed.grant.rights, &signed.grant.devices),
        (Rights::View, &ids)
    );
    let listed = tokens.list();
    assert_eq!(
        (listed[1].rights, &listed[1].devices),
        (Some(Rights::View), &ids)
    );
}

/// What a later service, an earlier one or a hand wrote into the file.
#[test]
fn only_a_known_level_gets_in() {
    let folder = Folder::make("levels");
    let token = Tokens::load(&folder.0).add(&named("laptop")).unwrap().token;
    let mut file: serde_json::Value = serde_json::from_str(&folder.text()).unwrap();
    let mut sign_in = |rights: serde_json::Value, devices: serde_json::Value| {
        let kept = file["tokens"][0].as_object_mut().unwrap();
        for (member, value) in [("rights", rights), ("devices", devices)] {
            kept.remove(member);
            if !value.is_null() {
                kept.insert(member.into(), value);
            }
        }
        fs::write(folder.0.join(FOLDER).join(FILE), file.to_string()).unwrap();
        let tokens = Tokens::load(&folder.0);
        let signed = tokens.sign_in(&token, &link());
        let listed = tokens.list().first().and_then(|token| token.rights);
        let rights = signed.map(|signed| signed.grant.rights);
        assert_eq!(rights, listed, "the list says who gets in");
        rights
    };
    let none = serde_json::Value::Null;
    assert_eq!(
        sign_in(none.clone(), none.clone()),
        Some(Rights::Manage),
        "as before there were levels"
    );
    assert_eq!(
        sign_in(json!("control"), json!(["a"])),
        Some(Rights::Control)
    );
    assert_eq!(sign_in(json!("owner"), none.clone()), None);
    assert_eq!(sign_in(json!("View"), none.clone()), None);
    assert_eq!(sign_in(json!(""), none.clone()), None);
    assert_eq!(sign_in(json!(3), none.clone()), None);
    assert_eq!(sign_in(json!("manage"), json!(["a"])), None);
    assert_eq!(sign_in(none.clone(), json!(["a"])), None);
    // Another token still works, and the level nobody knows stays in the file.
    sign_in(json!("owner"), none);
    let tokens = Tokens::load(&folder.0);
    let other = tokens.add(&named("other")).unwrap();
    assert!(tokens.sign_in(&other.token, &link()).is_some());
    assert!(folder.text().contains(r#""rights": "owner""#));
}
