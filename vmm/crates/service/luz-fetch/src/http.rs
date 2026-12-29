// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! HTTPS downloads: the system's TLS and root certificates, redirects followed (GitHub sends release assets to its
//! storage), a broken download resumed with `Range`, each file hashed while it streams.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::error::{FetchError, Result};

const CONNECT: Duration = Duration::from_secs(20);
/// A source that sends nothing for this long is taken as gone; the download resumes on the next attempt.
const IDLE: Duration = Duration::from_secs(60);
const CHUNK: usize = 1 << 20;

/// What a file should be: its size and SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected<'a> {
    pub size: u64,
    pub sha256: &'a str,
}

pub struct Http {
    agent: Agent,
}

/// The system's TLS and its root certificates.
pub(crate) fn tls() -> TlsConfig {
    TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build()
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Http {
    pub fn new() -> Http {
        let config = Agent::config_builder()
            .timeout_connect(Some(CONNECT))
            .timeout_recv_response(Some(IDLE))
            .timeout_per_read(Some(IDLE))
            .http_status_as_error(false)
            .max_redirects(10)
            .tls_config(tls())
            .build();
        Http {
            agent: Agent::new_with_config(config),
        }
    }

    /// A small document (catalog, manifest, signature) of at most `limit` bytes.
    pub fn document(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        check_address(url)?;
        let response = self.agent.get(url).call().map_err(|e| unreached(url, &e))?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(refused(url, status));
        }
        response
            .into_body()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| FetchError::network(url, e.to_string()))
    }

    /// Downloads `url` into `path`, continuing a partial file with `Range`. A file of the wrong size or digest is
    /// deleted; a cut connection keeps what arrived for the next attempt.
    pub fn download(
        &self,
        url: &str,
        path: &Path,
        expected: &Expected,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<()> {
        check_address(url)?;
        let mut have = fs::metadata(path).map_or(0, |m| m.len());
        if have > expected.size {
            fs::remove_file(path).map_err(|e| FetchError::io(path, e))?;
            have = 0;
        }
        let mut hasher = Sha256::new();
        if have > 0 {
            hash_file(path, &mut hasher)?;
            progress(have);
        }
        if have < expected.size {
            have = self.fetch_rest(url, path, have, &mut hasher, cancel, progress)?;
        }
        if have != expected.size {
            return Err(FetchError::network(
                url,
                format!("the download ended at {have} of {} bytes", expected.size),
            ));
        }
        let digest = hex(&hasher.finalize());
        if digest != expected.sha256 {
            fs::remove_file(path).ok();
            return Err(FetchError::mismatch(
                url,
                format!("SHA-256 {digest} is not the manifest's"),
            ));
        }
        Ok(())
    }

    /// Requests the bytes from `have` on and appends them; a source that ignores `Range` sends the whole file.
    fn fetch_rest(
        &self,
        url: &str,
        path: &Path,
        mut have: u64,
        hasher: &mut Sha256,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64> {
        let mut request = self.agent.get(url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let response = request.call().map_err(|e| unreached(url, &e))?;
        let status = response.status().as_u16();
        let append = match status {
            206 if have > 0 => true,
            200 => false,
            other => return Err(refused(url, other)),
        };
        if !append && have > 0 {
            *hasher = Sha256::new();
            progress(0);
            have = 0;
        }
        let mut out = OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(path)
            .map_err(|e| FetchError::io(path, e))?;
        let mut body = response
            .into_body()
            .into_with_config()
            .limit(u64::MAX)
            .reader();
        let mut buffer = vec![0u8; CHUNK];
        loop {
            if cancel.load(Ordering::Relaxed) {
                out.sync_all().ok();
                return Err(FetchError::cancelled());
            }
            let n = match body.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                // A cut connection: keep what arrived, the caller reports the short size.
                Err(_) => break,
            };
            out.write_all(&buffer[..n])
                .map_err(|e| FetchError::io(path, e))?;
            hasher.update(&buffer[..n]);
            have += n as u64;
            progress(have);
        }
        out.sync_all().map_err(|e| FetchError::io(path, e))?;
        Ok(have)
    }
}

/// No answer: no network, no such host, a refused or silent connection.
fn unreached(url: &str, error: &ureq::Error) -> FetchError {
    let cause = match error {
        ureq::Error::Io(error) => error.to_string(),
        other => other.to_string(),
    };
    FetchError::network(url, format!("the source cannot be reached: {cause}"))
}

/// An answer that is not the file: a source without a release answers 404.
fn refused(url: &str, status: u16) -> FetchError {
    let text = match status {
        404 | 410 => format!("nothing is published at this address (the source answered {status})"),
        _ => format!("the source answered {status}"),
    };
    FetchError::network(url, text)
}

/// `https://`, or plain `http://` to this machine (tests, a local mirror).
pub fn check_address(url: &str) -> Result<()> {
    if url.starts_with("https://") {
        return Ok(());
    }
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|prefix| {
            url.strip_prefix(prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
        });
    if local {
        Ok(())
    } else {
        Err(FetchError::network(
            url,
            "only https:// addresses are downloaded",
        ))
    }
}

pub(crate) fn hash_file(path: &Path, hasher: &mut Sha256) -> Result<()> {
    let mut file = File::open(path).map_err(|e| FetchError::io(path, e))?;
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let n = file
            .read(&mut buffer)
            .map_err(|e| FetchError::io(path, e))?;
        if n == 0 {
            return Ok(());
        }
        hasher.update(&buffer[..n]);
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a byte string, as `docs/packs.md` writes it.
pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}
