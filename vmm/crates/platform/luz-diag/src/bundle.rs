// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The archive itself: a zip written beside its place and renamed at the end, with a manifest of sizes and SHA-256. The
//! newest [`KEPT`] stay in the folder.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const KEPT: usize = 10;
const MANIFEST: &str = "manifest.json";
/// Longer names of devices are cut in the name of the file.
const NAME_LENGTH: usize = 40;
/// A part this old belongs to a service that ended while it wrote.
const ABANDONED: Duration = Duration::from_secs(3600);

/// A file of the bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size_bytes: u64,
}

/// What is not, or not whole, in the bundle, with the reason for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub name: String,
    pub reason: String,
}

/// A finished bundle.
#[derive(Debug)]
pub struct Made {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub files: Vec<Entry>,
    pub left_out: Vec<LeftOut>,
}

/// A bundle that is being written; dropped before [`Bundle::finish`], it leaves nothing behind.
pub struct Bundle {
    /// `None` once it is finished.
    zip: Option<ZipWriter<BufWriter<File>>>,
    part: PathBuf,
    path: PathBuf,
    entries: Vec<Entry>,
    sums: Vec<String>,
    left_out: Vec<LeftOut>,
}

impl Drop for Bundle {
    fn drop(&mut self) {
        if self.zip.take().is_some() {
            let _ = fs::remove_file(&self.part);
        }
    }
}

impl Bundle {
    /// Begins `<device>-<time>.zip` in `folder`.
    pub fn begin(folder: &Path, device: &str, at: SystemTime) -> io::Result<Bundle> {
        fs::create_dir_all(folder)?;
        let name = format!("{}-{}", file_name(device), stamp(at));
        for number in 1..100 {
            let name = match number {
                1 => name.clone(),
                _ => format!("{name}-{number}"),
            };
            let path = folder.join(format!("{name}.zip"));
            let part = folder.join(format!("{name}.part"));
            if path.exists() {
                continue;
            }
            // Two calls of the same second: the second one takes the next number.
            match File::create_new(&part) {
                Ok(file) => {
                    return Ok(Bundle {
                        zip: Some(ZipWriter::new(BufWriter::new(file))),
                        part,
                        path,
                        entries: Vec::new(),
                        sums: Vec::new(),
                        left_out: Vec::new(),
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("too many bundles in one second"))
    }

    fn start(&mut self, name: &str) -> io::Result<&mut ZipWriter<BufWriter<File>>> {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let zip = self.zip.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        zip.start_file(name, options).map_err(io::Error::other)?;
        Ok(zip)
    }

    /// Puts `content` in as `name`.
    pub fn add(&mut self, name: &str, content: &[u8]) -> io::Result<()> {
        self.start(name)?.write_all(content)?;
        let sum = Sha256::digest(content);
        self.sums
            .push(sum.iter().map(|byte| format!("{byte:02x}")).collect());
        self.entries.push(Entry {
            name: name.into(),
            size_bytes: content.len() as u64,
        });
        Ok(())
    }

    pub fn add_document(&mut self, name: &str, document: &Value) -> io::Result<()> {
        let mut text = serde_json::to_string_pretty(document)?;
        text.push('\n');
        self.add(name, text.as_bytes())
    }

    pub fn leave_out(&mut self, name: impl Into<String>, reason: impl Into<String>) {
        self.left_out.push(LeftOut {
            name: name.into(),
            reason: reason.into(),
        });
    }

    /// Writes the manifest, gives the bundle its name and deletes the oldest ones.
    pub fn finish(mut self) -> io::Result<Made> {
        let files: Vec<Value> = self
            .entries
            .iter()
            .zip(&self.sums)
            .map(|(entry, sum)| {
                json!({ "name": entry.name, "size_bytes": entry.size_bytes, "sha256": sum })
            })
            .collect();
        let left_out: Vec<Value> = self
            .left_out
            .iter()
            .map(|entry| json!({ "name": entry.name, "reason": entry.reason }))
            .collect();
        self.add_document(MANIFEST, &json!({ "files": files, "left_out": left_out }))?;
        let written = self.close();
        if let Err(error) = written {
            let _ = fs::remove_file(&self.part);
            return Err(error);
        }
        let folder = self.path.parent().unwrap_or(Path::new("."));
        remove_oldest(folder, &self.path);
        Ok(Made {
            size_bytes: fs::metadata(&self.path)?.len(),
            path: self.path.clone(),
            files: std::mem::take(&mut self.entries),
            left_out: std::mem::take(&mut self.left_out),
        })
    }

    fn close(&mut self) -> io::Result<()> {
        let zip = self.zip.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let file = zip.finish().map_err(io::Error::other)?;
        file.into_inner().map_err(|error| error.into_error())?;
        fs::rename(&self.part, &self.path)
    }
}

/// All but the newest [`KEPT`]; `made` stays whatever the clock says.
fn remove_oldest(folder: &Path, made: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut bundles: Vec<(SystemTime, PathBuf)> = Vec::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        let Some(written) = fs::metadata(&path).and_then(|file| file.modified()).ok() else {
            continue;
        };
        match path.extension().and_then(|end| end.to_str()) {
            Some("zip") if path != made => bundles.push((written, path)),
            Some("part") if written.elapsed().is_ok_and(|age| age > ABANDONED) => {
                let _ = fs::remove_file(path);
            }
            _ => {}
        }
    }
    bundles.sort();
    let old = (bundles.len() + 1).saturating_sub(KEPT);
    for (_, bundle) in bundles.drain(..old) {
        let _ = fs::remove_file(bundle);
    }
}

/// The device's name as a part of a file name on any system.
fn file_name(device: &str) -> String {
    let plain = |c: char| {
        if c.is_alphanumeric() || "-_".contains(c) {
            c
        } else {
            '-'
        }
    };
    let name: String = device.chars().take(NAME_LENGTH).map(plain).collect();
    match name.trim_matches('-') {
        "" => "device".to_string(),
        name => name.to_string(),
    }
}

/// `20261224-074229`, UTC (the civil calendar of H. Hinnant's `civil_from_days`).
fn stamp(at: SystemTime) -> String {
    let seconds = at
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (days, rest) = (seconds / 86_400 + 719_468, seconds % 86_400);
    let (era, day_of_era) = (days / 146_097, days % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let (hour, minute, second) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

#[cfg(test)]
#[path = "bundle_tests.rs"]
mod tests;
