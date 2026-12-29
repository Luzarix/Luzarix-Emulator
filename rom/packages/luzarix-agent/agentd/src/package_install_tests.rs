// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The order of the parts, the limits of an installation and `pm`'s refusals, with a stand-in for `pm`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::{fs, io};

use serde_json::{Value, json};

use super::{Installer, OPEN};
use crate::pm::{Pm, Sink};

#[derive(Default)]
struct Record {
    calls: Vec<String>,
    bytes: Vec<u8>,
    refuse_commit: Option<&'static str>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Record>>, Arc<Data>);

/// A `/data` of one test's own.
struct Data(PathBuf);

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Default for Data {
    fn default() -> Data {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("luzarix-install-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Data(path)
    }
}

impl Fake {
    /// What is written down of the open session.
    fn written_down(&self) -> Option<String> {
        fs::read_to_string(self.1.0.join(OPEN)).ok()
    }

    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().calls.clone()
    }

    fn note(&self, call: impl Into<String>) {
        self.0.lock().unwrap().calls.push(call.into());
    }
}

impl Sink for Fake {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.0.lock().unwrap().bytes.extend_from_slice(data);
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        self.note("finish");
        Ok(())
    }
}

impl Pm for Fake {
    fn create(&self, size: u64) -> Result<u32, String> {
        self.note(format!("create {size}"));
        Ok(7)
    }

    fn writer(&self, session: u32, file: &str, size: u64) -> Result<Box<dyn Sink>, String> {
        self.note(format!("write {session} {file} {size}"));
        Ok(Box::new(self.clone()))
    }

    fn commit(&self, session: u32) -> Result<(), String> {
        self.note(format!("commit {session}"));
        self.0.lock().unwrap().refuse_commit.map_or(Ok(()), |reason| Err(reason.into()))
    }

    fn abandon(&self, session: u32) {
        self.note(format!("abandon {session}"));
    }

    fn packages(&self) -> Result<String, String> {
        let committed = self.0.lock().unwrap().calls.iter().any(|call| call.starts_with("commit"));
        Ok(if committed { "package:/data/app/a/base.apk=com.a\n".into() } else { String::new() })
    }

    fn dump(&self, package: &str) -> Result<String, String> {
        Ok(format!("Package [{package}]\n versionCode=3 minSdk=21\n versionName=1.2\n"))
    }
}

fn begin(installer: &Installer<Fake>, size: u64) -> Result<u64, &'static str> {
    let answer = installer.begin(&json!({"name": "a.apk", "size": size}), &installer.pm.1.0);
    answer.map(|value| value["session"].as_u64().unwrap()).map_err(|error| error.0)
}

fn write(installer: &Installer<Fake>, session: u64, file: &str, size: u64, data: &str) -> Result<Value, &'static str> {
    let params = json!({"session": session, "file": file, "size": size, "data": data});
    installer.write(&params).map_err(|error| error.0)
}

#[test]
fn an_app_of_two_files_is_written_in_order_and_committed() {
    let fake = Fake::default();
    let installer = Installer::new(fake.clone());
    let session = begin(&installer, 9).unwrap();
    assert_eq!(begin(&installer, 9), Err("busy"));
    write(&installer, session, "0.apk", 6, "Zm9v").unwrap();
    write(&installer, session, "0.apk", 6, "YmFy").unwrap();
    write(&installer, session, "1.apk", 3, "YmF6").unwrap();
    let done = installer.commit(&json!({"session": session})).unwrap();
    assert_eq!(done, json!({"package": "com.a", "version_name": "1.2", "version_code": 3, "updated": false}));
    let record = fake.0.lock().unwrap();
    assert_eq!(record.bytes, b"foobarbaz");
    assert_eq!(record.calls, ["create 9", "write 7 0.apk 6", "finish", "write 7 1.apk 3", "finish", "commit 7"]);
}

#[test]
fn what_does_not_fit_ends_the_installation() {
    for (file, size) in [("1.apk", 6), ("0.apk", 7), ("0.apk", 100)] {
        let fake = Fake::default();
        let installer = Installer::new(fake.clone());
        let session = begin(&installer, 6).unwrap();
        write(&installer, session, "0.apk", 6, "Zm9v").unwrap();
        assert_eq!(write(&installer, session, file, size, "YmFy"), Err("invalid_params"));
        assert_eq!(write(&installer, session, "0.apk", 6, "YmFy"), Err("not_found"));
        assert!(fake.0.lock().unwrap().calls.contains(&"abandon 7".to_owned()));
    }
}

#[test]
fn names_and_unfinished_files_are_refused() {
    let installer = Installer::new(Fake::default());
    assert_eq!(begin(&installer, 0), Err("invalid_params"));
    assert_eq!(begin(&installer, 1 << 40), Err("no_space"));
    let session = begin(&installer, 6).unwrap();
    for file in ["../a.apk", "-r.apk", "a b.apk", "a.zip", ".apk"] {
        assert_eq!(write(&installer, session, file, 6, "Zm9v"), Err("invalid_params"), "{file}");
    }
    write(&installer, session, "0.apk", 6, "Zm9v").unwrap();
    let early = installer.commit(&json!({"session": session})).unwrap_err();
    assert_eq!(early.0, "invalid_params");
    installer.abort(&json!({"session": session})).unwrap();
    assert!(begin(&installer, 6).is_ok());
}

#[test]
fn a_refusal_of_android_is_passed_on_and_the_session_abandoned() {
    let fake = Fake::default();
    fake.0.lock().unwrap().refuse_commit = Some("INSTALL_FAILED_NO_MATCHING_ABIS: nothing for x86_64");
    let installer = Installer::new(fake.clone());
    let session = begin(&installer, 3).unwrap();
    write(&installer, session, "0.apk", 3, "Zm9v").unwrap();
    let refusal = installer.commit(&json!({"session": session})).unwrap_err();
    assert_eq!(refusal, ("refused", "INSTALL_FAILED_NO_MATCHING_ABIS: nothing for x86_64".to_owned()));
    assert_eq!(fake.0.lock().unwrap().calls.last().unwrap(), "abandon 7");
}

#[test]
fn an_installation_nobody_feeds_is_abandoned() {
    let fake = Fake::default();
    let installer = Installer::new(fake.clone());
    begin(&installer, 3).unwrap();
    installer.reap();
    assert_eq!(begin(&installer, 3), Err("busy"));
    let long_ago = std::time::Instant::now().checked_sub(crate::staging::IDLE);
    if let (Some(install), Some(long_ago)) = (installer.lock().as_mut(), long_ago) {
        install.touched = long_ago;
    }
    assert!(begin(&installer, 3).is_ok());
    assert!(fake.0.lock().unwrap().calls.contains(&"abandon 7".to_owned()));
}

#[test]
fn a_session_left_open_is_abandoned_once() {
    let fake = Fake::default();
    let installer = Installer::new(fake.clone());
    fs::create_dir_all(fake.1.0.join(OPEN).parent().unwrap()).unwrap();
    fs::write(fake.1.0.join(OPEN), "41").unwrap();
    installer.clear(&fake.1.0);
    installer.clear(&fake.1.0);
    assert_eq!(fake.calls(), ["abandon 41"]);

    fs::write(fake.1.0.join(OPEN), "42").unwrap();
    begin(&installer, 6).unwrap();
    assert_eq!(fake.calls(), ["abandon 41", "abandon 42", "create 6"]);
    installer.clear(&fake.1.0);
    assert_eq!(fake.calls().len(), 3, "the running installation keeps its session");
    assert_eq!(fake.written_down().as_deref(), Some("7"));
}

#[test]
fn an_installation_that_ended_leaves_nothing_written_down() {
    let fake = Fake::default();
    let installer = Installer::new(fake.clone());
    let session = begin(&installer, 3).unwrap();
    installer.abort(&json!({"session": session})).unwrap();
    assert_eq!(fake.written_down(), None);
    let session = begin(&installer, 3).unwrap();
    write(&installer, session, "0.apk", 3, "Zm9v").unwrap();
    installer.commit(&json!({"session": session})).unwrap();
    assert_eq!(fake.written_down(), None);
}
