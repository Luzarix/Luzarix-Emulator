// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Android's package installer through `pm` (ADR 0032): a session, its files from standard input, the commit, and
//! what the commit installed. Every name is an argument; no shell reads a line made of them.

use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};

/// One file of a session being written.
pub trait Sink: Send {
    fn write(&mut self, data: &[u8]) -> io::Result<()>;
    /// The end of the file: `pm`'s answer, or why it refused.
    fn finish(self: Box<Self>) -> Result<(), String>;
}

/// What the installation needs of `pm`; a fake stands in for it in tests. An `Err` is `pm`'s reason.
pub trait Pm: Send + Sync {
    fn create(&self, size: u64) -> Result<u32, String>;
    fn writer(&self, session: u32, file: &str, size: u64) -> Result<Box<dyn Sink>, String>;
    fn commit(&self, session: u32) -> Result<(), String>;
    fn abandon(&self, session: u32);
    /// The output of `pm list packages -f`.
    fn packages(&self) -> Result<String, String>;
    /// The output of `dumpsys package <package>`.
    fn dump(&self, package: &str) -> Result<String, String>;
}

pub struct System;

fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| format!("{program}: {e}"))?;
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8_lossy(&text).into_owned();
    if output.status.success() { Ok(text) } else { Err(reason(&text)) }
}

fn pm(args: &[&str]) -> Result<String, String> {
    output("/system/bin/pm", args)
}

/// `pm`'s reason: the inside of `Failure [INSTALL_FAILED_…: text]`, or else its whole answer.
pub fn reason(text: &str) -> String {
    let inside = text.split_once("Failure [").and_then(|(_, rest)| rest.rsplit_once(']')).map(|(inside, _)| inside);
    let reason = inside.unwrap_or(text).trim();
    let mut reason: String = reason.chars().take(1024).collect();
    if reason.is_empty() {
        reason.push_str("the package installer gave no reason");
    }
    reason
}

fn success(text: String) -> Result<String, String> {
    if text.trim_start().starts_with("Success") { Ok(text) } else { Err(reason(&text)) }
}

/// The session id of `Success: created install session [123]`.
pub fn session_id(text: &str) -> Option<u32> {
    text.split_once('[')?.1.split_once(']')?.0.parse().ok()
}

struct Writing(Child);

impl Sink for Writing {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.0.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?.write_all(data)
    }

    fn finish(mut self: Box<Self>) -> Result<(), String> {
        drop(self.0.stdin.take());
        let mut text = String::new();
        for stream in [self.0.stdout.take().map(boxed), self.0.stderr.take().map(boxed)].into_iter().flatten() {
            let _ = stream.take(16 * 1024).read_to_string(&mut text);
        }
        let done = self.0.wait().map_err(|e| format!("pm install-write: {e}"))?;
        if done.success() { success(text).map(|_| ()) } else { Err(reason(&text)) }
    }
}

fn boxed(stream: impl Read + 'static) -> Box<dyn Read> {
    Box::new(stream)
}

/// A writer dropped before its end stops `pm`, which would otherwise take the file as complete.
impl Drop for Writing {
    fn drop(&mut self) {
        if self.0.stdin.is_some() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

impl Pm for System {
    fn create(&self, size: u64) -> Result<u32, String> {
        let answer = success(pm(&["install-create", "-r", "-S", &size.to_string()])?)?;
        session_id(&answer).ok_or_else(|| reason(&answer))
    }

    fn writer(&self, session: u32, file: &str, size: u64) -> Result<Box<dyn Sink>, String> {
        let child = Command::new("/system/bin/pm")
            .args(["install-write", "-S", &size.to_string(), &session.to_string(), file, "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("pm: {e}"))?;
        Ok(Box::new(Writing(child)))
    }

    fn commit(&self, session: u32) -> Result<(), String> {
        success(pm(&["install-commit", &session.to_string()])?).map(|_| ())
    }

    fn abandon(&self, session: u32) {
        let _ = pm(&["install-abandon", &session.to_string()]);
    }

    fn packages(&self) -> Result<String, String> {
        pm(&["list", "packages", "-f"])
    }

    fn dump(&self, package: &str) -> Result<String, String> {
        output("/system/bin/dumpsys", &["package", package])
    }
}

/// `package:<path>=<name>` lines of `pm list packages -f`, as (name, path). The path may contain `=`.
pub fn installed(listed: &str) -> Vec<(&str, &str)> {
    listed
        .lines()
        .filter_map(|line| line.trim().strip_prefix("package:")?.rsplit_once('='))
        .map(|(path, name)| (name, path))
        .collect()
}

/// The package a commit installed: the one whose APK is at a path it was not at before (every installation makes a new
/// folder), and whether it was there before.
pub fn changed(before: &str, after: &str) -> Option<(String, bool)> {
    let old = installed(before);
    let (name, _) = installed(after).into_iter().find(|entry| !old.contains(entry))?;
    Some((name.to_owned(), old.iter().any(|(known, _)| *known == name)))
}

/// `versionName` and `versionCode` of the first block of `dumpsys package`: the active install.
pub fn version(dump: &str) -> (String, u64) {
    let value = |key: &str| dump.lines().find_map(|line| line.trim().strip_prefix(key));
    let code = value("versionCode=").and_then(|rest| rest.split_whitespace().next()?.parse().ok());
    (value("versionName=").unwrap_or_default().trim().to_owned(), code.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_pm_are_read() {
        assert_eq!(session_id("Success: created install session [1884201]\n"), Some(1_884_201));
        assert_eq!(session_id("Error: java.lang.SecurityException"), None);
        let refusal = "Failure [INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 1 is older than current 2]\n";
        assert!(reason(refusal).starts_with("INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade"));
        let parse = "Failure [INSTALL_PARSE_FAILED_NOT_APK: Failed to parse /data/app/vmdl1.tmp/a.apk]";
        assert!(reason(parse).starts_with("INSTALL_PARSE_FAILED_NOT_APK"));
        assert_eq!(reason("Error: closed\n"), "Error: closed");
        assert!(!reason("").is_empty());
        assert!(success("Success\n".into()).is_ok());
    }

    #[test]
    fn the_installed_package_is_the_one_that_moved() {
        let before = "package:/system/app/A/A.apk=com.a\npackage:/data/app/~~x==/com.b-1==/base.apk=com.b\n";
        let added = format!("{before}package:/data/app/~~n==/com.c-1==/base.apk=com.c\n");
        assert_eq!(changed(before, &added), Some(("com.c".into(), false)));
        let again = before.replace("~~x==", "~~y==");
        assert_eq!(changed(before, &again), Some(("com.b".into(), true)));
        assert_eq!(changed(before, before), None);
    }

    #[test]
    fn versions_come_from_the_active_install() {
        let dump = "Packages:\n  Package [com.b] (1):\n    versionCode=42 minSdk=24 targetSdk=35\n    versionName=2.1 beta\nHidden system packages:\n    versionCode=1\n    versionName=1.0\n";
        assert_eq!(version(dump), ("2.1 beta".into(), 42));
        assert_eq!(version("nothing"), (String::new(), 0));
    }
}
