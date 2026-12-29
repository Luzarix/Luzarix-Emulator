// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Installing an app the host sends (ADR 0032), one installation at a time:
//!
//! - `package.install_begin {name, size}` → `{session}`: `size` is the bytes of all its files.
//! - `package.install_write {session, file, size, data}`: the parts of one APK (`file`, its `size`; `data` base64, at
//!   most 256 KiB), in order; the files of one app (splits) follow each other.
//! - `package.install_commit {session}` → `{package, version_name, version_code, updated}`; a refusal of Android has
//!   the kind `refused` and its reason as the message.
//! - `package.install_abort {session}`.
//!
//! An installation without a part for 60 s is abandoned; one that a stopped agent or device left open, at the next start.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use serde_json::{Value, json};

use crate::ops::{Outcome, text};
use crate::pm::{self, Pm, Sink, System};
use crate::staging::{self, invalid};

const DATA: &str = "/data";
/// What `/data` keeps free beside an app: its compiled code and the system's own needs.
const SPARE: u64 = 128 * 1024 * 1024;
const FILES_LIMIT: usize = 64;
/// Under `/data`, the session of `pm` that is open: Android itself keeps an unfinished one, with its bytes, for days.
const OPEN: &str = "luzarix/install-session";

struct Writing {
    file: String,
    size: u64,
    got: u64,
    sink: Box<dyn Sink>,
}

struct Install {
    session: u64,
    pm_session: u32,
    size: u64,
    done: u64,
    files: Vec<String>,
    writing: Option<Writing>,
    touched: Instant,
    /// The file [`OPEN`]; it goes with the installation.
    note: PathBuf,
}

impl Drop for Install {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.note);
    }
}

/// The installations of this agent; `ops` uses the one of the system's `pm`.
pub struct Installer<P: Pm> {
    pm: P,
    current: Mutex<Option<Install>>,
}

static INSTALLER: Installer<System> = Installer::new(System);

/// Writes the open session down before a byte of the app is sent, on the disk itself: the device may stop at any time.
fn write_down(note: &Path, pm_session: u32) -> io::Result<()> {
    if let Some(folder) = note.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create(note)?;
    write!(file, "{pm_session}")?;
    file.sync_all()
}

fn refused(reason: String) -> (&'static str, String) {
    ("refused", reason)
}

/// The name of a file inside a session: `pm` makes a file of it.
fn file_name(params: &Value) -> Result<&str, (&'static str, String)> {
    let name = text(params, "file")?;
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if !plain || name.len() > 128 || !name.ends_with(".apk") || name.starts_with(['.', '-']) {
        return Err(invalid("file must be a plain name ending in .apk"));
    }
    Ok(name)
}

impl<P: Pm> Installer<P> {
    pub const fn new(pm: P) -> Installer<P> {
        Installer { pm, current: Mutex::new(None) }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Install>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn drop_current(&self, slot: &mut Option<Install>) {
        if let Some(mut install) = slot.take() {
            drop(install.writing.take());
            self.pm.abandon(install.pm_session);
        }
    }

    pub fn reap(&self) {
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|install| install.touched.elapsed() >= staging::IDLE) {
            self.drop_current(&mut slot);
        }
    }

    /// Abandons the session a stopped agent or device left open.
    pub fn clear(&self, data: &Path) {
        let slot = self.lock();
        if slot.is_none() {
            self.abandon_left_over(data);
        }
    }

    /// Only while the lock is held and there is no installation: it would take the running one's session.
    fn abandon_left_over(&self, data: &Path) {
        let note = data.join(OPEN);
        let Ok(text) = fs::read_to_string(&note) else {
            return;
        };
        if let Ok(pm_session) = text.trim().parse() {
            self.pm.abandon(pm_session);
        }
        let _ = fs::remove_file(note);
    }

    pub fn begin(&self, params: &Value, data: &Path) -> Outcome {
        let name = text(params, "name")?;
        if name.is_empty() || name.len() > 1024 || name.chars().any(char::is_control) {
            return Err(invalid("name is empty, too long or has control characters"));
        }
        let size = staging::size(params)?;
        if size == 0 {
            return Err(invalid("size must not be zero"));
        }
        self.reap();
        let mut slot = self.lock();
        if slot.is_some() {
            return Err(("busy", "another installation is running".to_owned()));
        }
        self.abandon_left_over(data);
        staging::room(data, size, SPARE)?;
        let pm_session = self.pm.create(size).map_err(refused)?;
        let note = data.join(OPEN);
        if let Err(error) = write_down(&note, pm_session) {
            // The app can still be installed; only an installation cut off would stay.
            eprintln!("luzarix-agentd: {}: {error}", note.display());
        }
        let session = staging::next_session();
        let touched = Instant::now();
        *slot = Some(Install { session, pm_session, size, done: 0, files: Vec::new(), writing: None, touched, note });
        Ok(json!({"session": session}))
    }

    pub fn write(&self, params: &Value) -> Outcome {
        let session = staging::number(params, "session")?;
        let file = file_name(params)?;
        let size = staging::size(params)?;
        let data = staging::part(params)?;
        let mut slot = self.lock();
        let install = slot.as_mut().filter(|install| install.session == session);
        let install = install.ok_or(("not_found", "no such installation".to_owned()))?;
        let written = self.append(install, file, size, &data);
        // A part that does not fit leaves a file nobody can finish: the installation ends.
        if written.is_err() {
            self.drop_current(&mut slot);
        } else if let Some(install) = slot.as_mut() {
            // The end of a large file takes Android a while: the minute counts from here.
            install.touched = Instant::now();
        }
        written.map(|()| json!({}))
    }

    fn append(&self, install: &mut Install, file: &str, size: u64, data: &[u8]) -> Result<(), (&'static str, String)> {
        install.touched = Instant::now();
        if install.writing.is_none() {
            if install.files.iter().any(|done| done == file) || install.files.len() >= FILES_LIMIT {
                return Err(invalid("the file was sent already, or there are too many"));
            }
            if size == 0 || install.done.saturating_add(size) > install.size {
                return Err(invalid("size does not fit the installation"));
            }
            let sink = self.pm.writer(install.pm_session, file, size).map_err(refused)?;
            install.writing = Some(Writing { file: file.to_owned(), size, got: 0, sink });
        }
        let writing = install.writing.as_mut().ok_or(("internal_error", "no file".to_owned()))?;
        if writing.file != file || writing.size != size || writing.got + data.len() as u64 > size {
            return Err(invalid("parts are out of order or longer than the file"));
        }
        if let Err(error) = writing.sink.write(data) {
            // `pm` went away: its own words say why.
            let sink = install.writing.take().map(|writing| writing.sink);
            let reason = sink.and_then(|sink| sink.finish().err()).unwrap_or_else(|| error.to_string());
            return Err(refused(reason));
        }
        writing.got += data.len() as u64;
        if writing.got == size
            && let Some(writing) = install.writing.take()
        {
            writing.sink.finish().map_err(refused)?;
            install.done += size;
            install.files.push(writing.file);
        }
        Ok(())
    }

    pub fn commit(&self, params: &Value) -> Outcome {
        let session = staging::number(params, "session")?;
        let install = {
            let mut slot = self.lock();
            let found = slot.as_ref().filter(|install| install.session == session);
            let found = found.ok_or(("not_found", "no such installation".to_owned()))?;
            if found.writing.is_some() || found.done != found.size {
                return Err(invalid("not every file was sent whole"));
            }
            slot.take().ok_or(("internal_error", "no installation".to_owned()))?
        };
        let before = self.pm.packages().map_err(|e| ("internal_error", e))?;
        if let Err(reason) = self.pm.commit(install.pm_session) {
            self.pm.abandon(install.pm_session);
            return Err(refused(reason));
        }
        let after = self.pm.packages().map_err(|e| ("internal_error", e))?;
        let (package, updated) = pm::changed(&before, &after).unwrap_or_default();
        let dump = if package.is_empty() { String::new() } else { self.pm.dump(&package).unwrap_or_default() };
        let (version_name, version_code) = pm::version(&dump);
        Ok(json!({"package": package, "version_name": version_name, "version_code": version_code, "updated": updated}))
    }

    pub fn abort(&self, params: &Value) -> Outcome {
        let session = staging::number(params, "session")?;
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|install| install.session == session) {
            self.drop_current(&mut slot);
        }
        Ok(json!({}))
    }
}

pub fn reap() {
    INSTALLER.reap();
}

pub fn clear() {
    INSTALLER.clear(Path::new(DATA));
}

pub fn begin(params: &Value) -> Outcome {
    INSTALLER.begin(params, Path::new(DATA))
}

pub fn write(params: &Value) -> Outcome {
    INSTALLER.write(params)
}

pub fn commit(params: &Value) -> Outcome {
    INSTALLER.commit(params)
}

pub fn abort(params: &Value) -> Outcome {
    INSTALLER.abort(params)
}

#[cfg(test)]
#[path = "package_install_tests.rs"]
mod tests;
