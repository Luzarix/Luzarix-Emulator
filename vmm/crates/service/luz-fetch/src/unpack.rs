// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! From downloaded pieces to the installed file: parts joined in order, the joined stream hashed, zstd decoded,
//! the output hashed and checked against the manifest.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use ruzstd::decoding::StreamingDecoder;
use sha2::{Digest, Sha256};

use crate::error::{FetchError, Result};
use crate::http::hex;

const CHUNK: usize = 1 << 20;

/// The parts read one after another, hashed as they pass.
struct Joined {
    parts: Vec<PathBuf>,
    current: Option<File>,
    hasher: Sha256,
}

impl Joined {
    fn new(parts: &[PathBuf]) -> Joined {
        Joined {
            parts: parts.iter().rev().cloned().collect(),
            current: None,
            hasher: Sha256::new(),
        }
    }
}

impl Read for Joined {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.current.is_none() {
                match self.parts.pop() {
                    Some(path) => self.current = Some(File::open(path)?),
                    None => return Ok(0),
                }
            }
            let n = match self.current.as_mut() {
                Some(file) => file.read(buffer)?,
                None => 0,
            };
            if n > 0 {
                self.hasher.update(&buffer[..n]);
                return Ok(n);
            }
            self.current = None;
        }
    }
}

/// What the joined download and the installed file must be.
pub struct Unpack<'a> {
    /// The downloaded pieces in order (one when the file was not split).
    pub pieces: &'a [PathBuf],
    pub zstd: bool,
    /// SHA-256 of the joined download, checked when there were parts.
    pub joined_sha256: Option<&'a str>,
    pub sha256: &'a str,
    pub size: u64,
}

/// Writes the installed file to `out`; a wrong digest or size deletes it. `url` names the file in errors.
pub fn unpack(
    job: &Unpack,
    out: &Path,
    url: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<()> {
    let mut joined = BufReader::with_capacity(CHUNK, Joined::new(job.pieces));
    let mut file = File::create(out).map_err(|e| FetchError::io(out, e))?;
    let mut hasher = Sha256::new();
    let written = if job.zstd {
        frames(&mut joined, &mut file, &mut hasher, cancel, progress)
    } else {
        copy(&mut joined, &mut file, &mut hasher, cancel, progress, 0)
    };
    let joined = joined.into_inner();
    let written = match written {
        Ok(n) => n,
        Err(error) => {
            drop(file);
            fs::remove_file(out).ok();
            return Err(match error {
                Copy::Cancelled => FetchError::cancelled(),
                Copy::Write(e) => FetchError::io(out, e),
                Copy::Read(e) => {
                    FetchError::mismatch(url, format!("the download does not decode: {e}"))
                }
            });
        }
    };
    file.sync_all().map_err(|e| FetchError::io(out, e))?;
    drop(file);
    // The joined stream is hashed only as far as it was read: a zstd stream is read whole, a plain one too.
    let joined_digest = hex(&joined.hasher.finalize());
    let digest = hex(&hasher.finalize());
    let problem = if job.joined_sha256.is_some_and(|want| want != joined_digest) {
        Some("the joined parts are not the manifest's download".to_string())
    } else if written != job.size {
        Some(format!("{written} bytes instead of {}", job.size))
    } else if digest != job.sha256 {
        Some(format!("SHA-256 {digest} is not the manifest's"))
    } else {
        None
    };
    match problem {
        Some(problem) => {
            fs::remove_file(out).ok();
            Err(FetchError::mismatch(url, problem))
        }
        None => Ok(()),
    }
}

enum Copy {
    Cancelled,
    Read(io::Error),
    Write(io::Error),
}

/// Every zstd frame of the stream, one after another (a compressor may write several).
fn frames(
    input: &mut BufReader<Joined>,
    out: &mut File,
    hasher: &mut Sha256,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> std::result::Result<u64, Copy> {
    let mut done = 0u64;
    while !input.fill_buf().map_err(Copy::Read)?.is_empty() {
        let mut decoder = StreamingDecoder::new(&mut *input)
            .map_err(|e| Copy::Read(io::Error::other(e.to_string())))?;
        done = copy(&mut decoder, out, hasher, cancel, progress, done)?;
    }
    Ok(done)
}

fn copy(
    input: &mut dyn Read,
    out: &mut File,
    hasher: &mut Sha256,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
    mut done: u64,
) -> std::result::Result<u64, Copy> {
    let mut buffer = vec![0u8; CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Copy::Cancelled);
        }
        let n = input.read(&mut buffer).map_err(Copy::Read)?;
        if n == 0 {
            return Ok(done);
        }
        out.write_all(&buffer[..n]).map_err(Copy::Write)?;
        hasher.update(&buffer[..n]);
        done += n as u64;
        progress(done);
    }
}
