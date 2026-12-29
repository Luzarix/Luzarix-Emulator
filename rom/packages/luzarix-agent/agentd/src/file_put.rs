// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A file from the host into the device's Download folder (ADR 0032), one at a time:
//!
//! - `file.put_begin {name, size}` → `{session}`: `name` is a plain file name.
//! - `file.put_write {session, data}`: the parts in order (`data` base64, at most 256 KiB).
//! - `file.put_commit {session}` → `{name}`: the name it has; a taken name gets " (2)", nothing is overwritten.
//! - `file.put_abort {session}`.
//!
//! The parts go into a hidden file of the same folder, which is renamed at the end and handed to the media scanner.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use serde_json::{Value, json};

use crate::ops::{Outcome, text};
use crate::staging::{self, invalid};

/// The Download folder as root sees it, and as apps name it.
const FOLDER: &str = "/data/media/0/Download";
const SHARED: &str = "/storage/emulated/0/Download";
const PART_PREFIX: &str = ".luzarix-";
const SPARE: u64 = 64 * 1024 * 1024;
/// Bytes of a name; " (999)" still fits into the 255 of the filesystem.
const NAME_LIMIT: usize = 240;

struct Put {
    session: u64,
    folder: PathBuf,
    name: String,
    size: u64,
    got: u64,
    part: PathBuf,
    file: File,
    touched: Instant,
}

impl Drop for Put {
    fn drop(&mut self) {
        // After a commit the part has another name and this finds nothing.
        let _ = fs::remove_file(&self.part);
    }
}

#[derive(Default)]
pub struct Copies {
    current: Mutex<Option<Put>>,
}

static COPIES: Copies = Copies { current: Mutex::new(None) };

fn io_error(error: io::Error) -> (&'static str, String) {
    let kind = if error.kind() == io::ErrorKind::StorageFull { "no_space" } else { "internal_error" };
    (kind, error.to_string())
}

/// A name of a file in one folder, as shared storage accepts it.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_LIMIT
        && name != "."
        && name != ".."
        && !name.starts_with(PART_PREFIX)
        && !name.chars().any(|c| c.is_control() || "/\\\"*:<>?|".contains(c))
}

/// `name`, or with " (n)" before its extension.
fn numbered(name: &str, n: u32) -> String {
    if n < 2 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} ({n}).{extension}"),
        _ => format!("{name} ({n})"),
    }
}

impl Copies {
    fn lock(&self) -> MutexGuard<'_, Option<Put>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn reap(&self) {
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|put| put.touched.elapsed() >= staging::IDLE) {
            *slot = None;
        }
    }

    /// Removes the parts a stopped agent or device left.
    pub fn clear(&self, folder: &Path) {
        let slot = self.lock();
        if slot.is_none() {
            remove_left_over(folder);
        }
    }

    pub fn begin(&self, params: &Value, folder: &Path) -> Outcome {
        let name = text(params, "name")?;
        if !plain_name(name) {
            return Err(invalid("name must be a plain file name"));
        }
        let size = staging::size(params)?;
        self.reap();
        let mut slot = self.lock();
        if slot.is_some() {
            return Err(("busy", "another file is being copied".to_owned()));
        }
        if !folder.is_dir() {
            return Err(("unavailable", "the device has no Download folder yet".to_owned()));
        }
        remove_left_over(folder);
        staging::room(folder, size, SPARE)?;
        let session = staging::next_session();
        let part = folder.join(format!("{PART_PREFIX}{session}.part"));
        let file = OpenOptions::new().write(true).create_new(true).open(&part).map_err(io_error)?;
        let folder = folder.to_owned();
        *slot = Some(Put { session, folder, name: name.to_owned(), size, got: 0, part, file, touched: Instant::now() });
        Ok(json!({"session": session}))
    }

    pub fn write(&self, params: &Value) -> Outcome {
        let session = staging::number(params, "session")?;
        let data = staging::part(params)?;
        let mut slot = self.lock();
        let put = slot.as_mut().filter(|put| put.session == session).ok_or(("not_found", "no such copy".to_owned()))?;
        put.touched = Instant::now();
        let fits = put.got + data.len() as u64 <= put.size;
        let written = if fits { put.file.write_all(&data).map_err(io_error) } else { Err(invalid("data is longer than the file")) };
        match written {
            Ok(()) => put.got += data.len() as u64,
            Err(_) => *slot = None,
        }
        written.map(|()| json!({}))
    }

    /// The name the file got.
    pub fn commit(&self, params: &Value) -> Result<(PathBuf, String), (&'static str, String)> {
        let session = staging::number(params, "session")?;
        let mut slot = self.lock();
        let found = slot.as_ref().filter(|put| put.session == session).ok_or(("not_found", "no such copy".to_owned()))?;
        if found.got != found.size {
            return Err(invalid("the file was not sent whole"));
        }
        let put = slot.take().ok_or(("internal_error", "no copy".to_owned()))?;
        // As the other files there: the folder's owner, its permissions without the right to run.
        let like = fs::metadata(&put.folder).map_err(io_error)?;
        std::os::unix::fs::chown(&put.part, Some(like.uid()), Some(like.gid())).map_err(io_error)?;
        fs::set_permissions(&put.part, fs::Permissions::from_mode(like.mode() & 0o666)).map_err(io_error)?;
        put.file.sync_all().map_err(io_error)?;
        for n in 1..1000 {
            let name = numbered(&put.name, n);
            let target = put.folder.join(&name);
            // The empty file reserves the name; the rename then replaces only what is ours.
            match OpenOptions::new().write(true).create_new(true).open(&target) {
                Ok(_) => {
                    fs::rename(&put.part, &target).map_err(io_error)?;
                    return Ok((target, name));
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(io_error(error)),
            }
        }
        Err(("internal_error", "too many files of this name".to_owned()))
    }

    pub fn abort(&self, params: &Value) -> Outcome {
        let session = staging::number(params, "session")?;
        let mut slot = self.lock();
        if slot.as_ref().is_some_and(|put| put.session == session) {
            *slot = None;
        }
        Ok(json!({}))
    }
}

/// Parts a stopped agent or device left; there is no other copy while this is called.
fn remove_left_over(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(PART_PREFIX) && name.ends_with(".part") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub fn reap() {
    COPIES.reap();
}

pub fn clear() {
    COPIES.clear(Path::new(FOLDER));
}

pub fn begin(params: &Value) -> Outcome {
    COPIES.begin(params, Path::new(FOLDER))
}

pub fn write(params: &Value) -> Outcome {
    COPIES.write(params)
}

pub fn commit(params: &Value) -> Outcome {
    let (_, name) = COPIES.commit(params)?;
    // MediaProvider lists it at once; without this it appears at the next scan.
    let path = format!("{SHARED}/{name}");
    let args = ["call", "--uri", "content://media", "--method", "scan_file", "--arg", path.as_str()];
    if let Err((_, error)) = crate::ops::run("/system/bin/content", &args) {
        eprintln!("luzarix-agentd: media scan: {error}");
    }
    Ok(json!({"name": name}))
}

pub fn abort(params: &Value) -> Outcome {
    COPIES.abort(params)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("luzarix-put-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn copy(copies: &Copies, folder: &Path, name: &str) -> String {
        let session = copies.begin(&json!({"name": name, "size": 6}), folder).unwrap()["session"].clone();
        copies.write(&json!({"session": session, "data": "Zm9v"})).unwrap();
        assert_eq!(copies.commit(&json!({"session": session})).unwrap_err().0, "invalid_params");
        copies.write(&json!({"session": session, "data": "YmFy"})).unwrap();
        copies.commit(&json!({"session": session})).unwrap().1
    }

    #[test]
    fn a_taken_name_gets_a_number_and_nothing_is_overwritten() {
        let folder = folder("names");
        let copies = Copies::default();
        fs::write(folder.join("a.tar.gz"), "old").unwrap();
        assert_eq!(copy(&copies, &folder, "a.tar.gz"), "a.tar (2).gz");
        assert_eq!(copy(&copies, &folder, "a.tar.gz"), "a.tar (3).gz");
        assert_eq!(copy(&copies, &folder, ".profile"), ".profile");
        assert_eq!(copy(&copies, &folder, ".profile"), ".profile (2)");
        assert_eq!(fs::read_to_string(folder.join("a.tar.gz")).unwrap(), "old");
        assert_eq!(fs::read_to_string(folder.join("a.tar (2).gz")).unwrap(), "foobar");
        let mode = fs::metadata(folder.join(".profile")).unwrap().mode();
        assert_eq!(mode & 0o111, 0);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_path_is_not_a_name_and_an_aborted_copy_leaves_nothing() {
        let folder = folder("abort");
        let copies = Copies::default();
        for name in ["", "..", "a/b", "../x", "a\\b", "x\ny", ".luzarix-1.part", "a:b"] {
            let refusal = copies.begin(&json!({"name": name, "size": 1}), &folder).unwrap_err();
            assert_eq!(refusal.0, "invalid_params", "{name:?}");
        }
        fs::write(folder.join(".luzarix-99.part"), "left").unwrap();
        let session = copies.begin(&json!({"name": "b", "size": 3}), &folder).unwrap()["session"].clone();
        assert!(!folder.join(".luzarix-99.part").exists());
        assert_eq!(copies.begin(&json!({"name": "c", "size": 1}), &folder).unwrap_err().0, "busy");
        assert_eq!(copies.write(&json!({"session": session, "data": "Zm9vYmFy"})).unwrap_err().0, "invalid_params");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        let session = copies.begin(&json!({"name": "b", "size": 3}), &folder).unwrap()["session"].clone();
        copies.clear(&folder);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "a running copy keeps its part");
        copies.abort(&json!({"session": session})).unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::write(folder.join(".luzarix-99.part"), "left").unwrap();
        copies.clear(&folder);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(folder).unwrap();
    }
}
