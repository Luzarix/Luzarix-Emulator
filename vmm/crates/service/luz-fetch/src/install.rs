// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A pack's files into a staging folder, verified, then the folder renamed into place (`docs/packs.md`, "How
//! `luzd` installs"). A broken or cancelled pull keeps its staging folder; the next pull resumes from it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use luz_library::space;

use crate::catalog::{Fetched, FileEntry, check_path, resolve};
use crate::error::{FetchError, Result};
use crate::http::{Expected, Http};
use crate::unpack::{Unpack, unpack};

/// Stages of a pull as `pull.progress` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Manifest,
    Download,
    Unpack,
    Install,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Manifest => "manifest",
            Stage::Download => "download",
            Stage::Unpack => "unpack",
            Stage::Install => "install",
        }
    }
}

/// What a pull reports: the stage, bytes done of it and its total.
pub type Progress<'a> = &'a mut dyn FnMut(Stage, u64, u64);

/// Where the downloaded pieces wait inside the staging folder.
const PIECES: &str = ".pieces";

/// One file's pieces as downloaded: their addresses, what each must be and where it lands.
struct Piece {
    url: String,
    size: u64,
    sha256: String,
    path: PathBuf,
}

fn pieces(staging: &Path, base: &str, index: usize, file: &FileEntry) -> Vec<Piece> {
    let folder = staging.join(PIECES);
    match &file.download {
        Some(download) if !download.parts.is_empty() => download
            .parts
            .iter()
            .enumerate()
            .map(|(n, part)| Piece {
                url: resolve(base, &part.url),
                size: part.size_bytes,
                sha256: part.sha256.clone(),
                path: folder.join(format!("{index}.{n}")),
            })
            .collect(),
        Some(download) => vec![Piece {
            url: resolve(base, &file.url),
            size: download.size_bytes,
            sha256: download.sha256.clone(),
            path: folder.join(format!("{index}")),
        }],
        None => vec![Piece {
            url: resolve(base, &file.url),
            size: file.size_bytes,
            sha256: file.sha256.clone(),
            path: folder.join(format!("{index}")),
        }],
    }
}

/// Downloads and verifies every file of `fetched` into `staging`, with `pack.json` and its signature last.
pub fn stage(
    http: &Http,
    fetched: &Fetched,
    staging: &Path,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<()> {
    let files = &fetched.manifest.files;
    for file in files {
        check_path(&fetched.url, &file.path)?;
    }
    fs::create_dir_all(staging.join(PIECES)).map_err(|e| FetchError::io(staging, e))?;
    let plan: Vec<(usize, &FileEntry, Vec<Piece>)> = files
        .iter()
        .enumerate()
        .filter(|(_, file)| !installed(staging, file))
        .map(|(i, file)| (i, file, pieces(staging, &fetched.url, i, file)))
        .collect();
    check_room(staging, room(&plan))?;
    let total: u64 = plan.iter().flat_map(|(_, _, p)| p).map(|p| p.size).sum();
    let mut before = 0u64;
    for piece in plan.iter().flat_map(|(_, _, p)| p) {
        let expected = Expected {
            size: piece.size,
            sha256: &piece.sha256,
        };
        let mut seen = |done: u64| progress(Stage::Download, before + done, total);
        http.download(&piece.url, &piece.path, &expected, cancel, &mut seen)?;
        before += piece.size;
    }
    let total: u64 = plan.iter().map(|(_, file, _)| file.size_bytes).sum();
    let mut before = 0u64;
    for (_, file, pieces) in &plan {
        place(staging, &fetched.url, file, pieces, cancel, &mut |done| {
            progress(Stage::Unpack, before + done, total)
        })?;
        before += file.size_bytes;
    }
    fs::remove_dir_all(staging.join(PIECES)).ok();
    write(staging, "pack.json", &fetched.bytes)?;
    write(staging, "pack.json.minisig", &fetched.signature)
}

/// The most the rest of a pull adds to the disk at one moment: every piece is there before the first file is
/// unpacked, and a file's pieces go once it is.
fn room(plan: &[(usize, &FileEntry, Vec<Piece>)]) -> u64 {
    let pieces = |pieces: &[Piece]| pieces.iter().map(|p| p.size).sum::<u64>();
    let present: u64 = plan
        .iter()
        .flat_map(|(_, _, p)| p)
        .map(|p| fs::metadata(&p.path).map_or(0, |m| m.len().min(p.size)))
        .sum();
    let mut held: u64 = plan.iter().map(|(_, _, p)| pieces(p)).sum();
    let mut most = held;
    // A file without `download` is renamed into its place.
    for (_, file, p) in plan.iter().filter(|(_, file, _)| file.download.is_some()) {
        held = held.saturating_add(file.size_bytes);
        most = most.max(held);
        held = held.saturating_sub(pieces(p));
    }
    most.saturating_sub(present)
}

/// Said before gigabytes are downloaded, not after. A refused pull leaves no empty folder; what an earlier attempt
/// downloaded stays.
fn check_room(staging: &Path, bytes: u64) -> Result<()> {
    space::check(staging, bytes).map_err(|e| {
        // Only empty folders are removed by this.
        fs::remove_dir(staging.join(PIECES)).ok();
        fs::remove_dir(staging).ok();
        let needed = format!(
            "the download needs {} MB more on the disk",
            bytes / 1_000_000 + 1
        );
        FetchError::io(staging, format!("{needed}: {e}"))
    })
}

/// A file a previous attempt already placed: present with its size (it was verified before it was placed).
fn installed(staging: &Path, file: &FileEntry) -> bool {
    fs::metadata(staging.join(&file.path)).is_ok_and(|m| m.len() == file.size_bytes)
}

/// The file's pieces into its place: renamed when it was downloaded as it is, else joined and decoded.
fn place(
    staging: &Path,
    base: &str,
    file: &FileEntry,
    pieces: &[Piece],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<()> {
    let target = staging.join(&file.path);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| FetchError::io(parent, e))?;
    }
    let zstd = match file.compression.as_deref() {
        None | Some("none") => false,
        Some("zstd") => true,
        Some(other) => {
            return Err(FetchError::format(
                base,
                format!("unknown compression `{other}` of {}", file.path),
            ));
        }
    };
    let url = resolve(base, &file.url);
    if !zstd && pieces.len() == 1 {
        // Downloaded as it is installed: the download already checked its size and digest.
        fs::rename(&pieces[0].path, &target).map_err(|e| FetchError::io(&target, e))?;
        progress(file.size_bytes);
        return Ok(());
    }
    let paths: Vec<PathBuf> = pieces.iter().map(|p| p.path.clone()).collect();
    let job = Unpack {
        pieces: &paths,
        zstd,
        joined_sha256: file.download.as_ref().map(|d| d.sha256.as_str()),
        sha256: &file.sha256,
        size: file.size_bytes,
    };
    let unpacking = target.with_file_name(format!(
        "{}.unpacking",
        target
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    unpack(&job, &unpacking, &url, cancel, progress)?;
    fs::rename(&unpacking, &target).map_err(|e| FetchError::io(&target, e))?;
    for path in paths {
        fs::remove_file(path).ok();
    }
    Ok(())
}

fn write(staging: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let path = staging.join(name);
    fs::write(&path, bytes).map_err(|e| FetchError::io(&path, e))
}

/// Moves the verified `staging` folder to `target`; an existing `target` (another version) is moved aside first
/// and deleted after. Fails without a change when the old folder cannot move (a running device holds its files).
pub fn commit(staging: &Path, target: &Path) -> Result<()> {
    let aside = target.with_file_name(format!(
        ".old-{}",
        target
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    if aside.exists() {
        fs::remove_dir_all(&aside).map_err(|e| FetchError::io(&aside, e))?;
    }
    let replaced = target.exists();
    if replaced {
        fs::rename(target, &aside).map_err(|e| FetchError::io(target, e))?;
    }
    if let Err(error) = fs::rename(staging, target) {
        if replaced {
            fs::rename(&aside, target).ok();
        }
        return Err(FetchError::io(target, error));
    }
    if replaced {
        fs::remove_dir_all(&aside).ok();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: u64, download: Option<u64>) -> FileEntry {
        let download = download.map(|size| serde_json::json!({ "sha256": "", "size_bytes": size }));
        serde_json::from_value(
            serde_json::json!({ "path": "a", "url": "a", "sha256": "", "size_bytes": size,
            "download": download }),
        )
        .unwrap()
    }

    #[test]
    fn the_room_a_pull_needs() {
        let staging = std::env::temp_dir().join(format!("luz-fetch-room-{}", std::process::id()));
        fs::create_dir_all(staging.join(PIECES)).unwrap();
        // 100 as it is; 40 for 500; 60 for 70.
        let files = [file(100, None), file(500, Some(40)), file(70, Some(60))];
        let plan: Vec<_> = files
            .iter()
            .enumerate()
            .map(|(i, f)| (i, f, pieces(&staging, "http://127.0.0.1/", i, f)))
            .collect();
        // All 200 downloaded, 500 unpacked, its 40 deleted, 70 unpacked.
        assert_eq!(room(&plan), 200 + 500 - 40 + 70);
        fs::write(staging.join(PIECES).join("0"), [0; 30]).unwrap();
        assert_eq!(room(&plan), 730 - 30, "what an attempt left is there");
        assert_eq!(room(&[]), 0);
        fs::remove_dir_all(staging).unwrap();
    }
}
