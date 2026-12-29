// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A release without the internet, for tests of the download and of its callers (feature `loopback`): a test signing
//! key (minisign `Ed`), a loopback HTTP server that answers like GitHub's release downloads (`latest/download`
//! redirects, `Range`, a connection cut or slowed on request) and packs published on it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

pub mod release;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey};

/// A minisign key made in the test (never the project's).
pub struct TestKey {
    key: SigningKey,
    id: [u8; 8],
}

impl TestKey {
    pub fn new(seed: u8) -> TestKey {
        TestKey {
            key: SigningKey::from_bytes(&[seed; 32]),
            id: [seed, 1, 2, 3, 4, 5, 6, 7],
        }
    }

    /// The base64 line of its minisign public key (`download.trusted_keys`).
    pub fn public_line(&self) -> String {
        let mut bytes = b"Ed".to_vec();
        bytes.extend_from_slice(&self.id);
        bytes.extend_from_slice(&self.key.verifying_key().to_bytes());
        base64(&bytes)
    }

    /// The `.minisig` text of `document` (algorithm `Ed`).
    pub fn sign(&self, document: &[u8]) -> Vec<u8> {
        let signature = self.key.sign(document).to_bytes();
        let comment = "timestamp:0\tfile:test";
        let global = self
            .key
            .sign(&[&signature[..], comment.as_bytes()].concat())
            .to_bytes();
        let mut line = b"Ed".to_vec();
        line.extend_from_slice(&self.id);
        line.extend_from_slice(&signature);
        format!(
            "untrusted comment: test signature\n{}\ntrusted comment: {comment}\n{}\n",
            base64(&line),
            base64(&global)
        )
        .into_bytes()
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// What the server holds and what it saw.
#[derive(Default)]
pub struct Files {
    pub assets: HashMap<String, Vec<u8>>,
    /// Paths whose next answer stops after this many body bytes.
    pub cut: HashMap<String, usize>,
    /// Paths answered in small pieces with this pause after each (a slow connection).
    pub slow: HashMap<String, Duration>,
    /// Every request: path and its `Range` header.
    pub seen: Vec<(String, Option<String>)>,
}

pub struct Server {
    pub url: String,
    pub files: Arc<Mutex<Files>>,
}

impl Server {
    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let files = Arc::new(Mutex::new(Files::default()));
        let shared = files.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let files = shared.clone();
                thread::spawn(move || answer(stream, &files));
            }
        });
        Server { url, files }
    }

    pub fn put(&self, path: &str, body: Vec<u8>) {
        self.files
            .lock()
            .expect("files")
            .assets
            .insert(path.into(), body);
    }

    pub fn cut(&self, path: &str, after: usize) {
        self.files
            .lock()
            .expect("files")
            .cut
            .insert(path.into(), after);
    }

    /// Answers `path` in pieces of 1000 bytes with `pause` after each, until told otherwise.
    pub fn slow(&self, path: &str, pause: Duration) {
        self.files
            .lock()
            .expect("files")
            .slow
            .insert(path.into(), pause);
    }

    pub fn seen(&self) -> Vec<(String, Option<String>)> {
        self.files.lock().expect("files").seen.clone()
    }
}

/// The path of the request and the start of its `Range`.
fn request(stream: &TcpStream) -> (String, Option<usize>) {
    let mut reader = BufReader::new(stream.try_clone().expect("clone"));
    let mut first = String::new();
    reader.read_line(&mut first).ok();
    let path = first.split(' ').nth(1).unwrap_or("/").to_string();
    let mut range = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
            range = value
                .trim()
                .strip_suffix('-')
                .and_then(|v| v.parse::<usize>().ok());
        }
    }
    (path, range)
}

fn answer(stream: TcpStream, files: &Mutex<Files>) {
    let (path, range) = request(&stream);
    let mut out = stream;
    let mut files = files.lock().expect("files");
    files
        .seen
        .push((path.clone(), range.map(|r| format!("bytes={r}-"))));
    // GitHub: `<repo>/releases/latest/download/<asset>` → the newest release's asset.
    if let Some(asset) = path.strip_prefix("/releases/latest/download/") {
        let to = format!("/releases/download/v0.1.0/{asset}");
        let head = format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        out.write_all(head.as_bytes()).ok();
        return;
    }
    let Some(body) = files.assets.get(&path).cloned() else {
        out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .ok();
        return;
    };
    let cut = files.cut.remove(&path);
    let slow = files.slow.get(&path).copied();
    drop(files);
    let from = range.unwrap_or(0).min(body.len());
    let status = if range.is_some() {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\nConnection: close\r\n\r\n",
        body.len() - from,
        body.len().saturating_sub(1),
        body.len()
    );
    out.write_all(head.as_bytes()).ok();
    let rest = &body[from..];
    let end = cut.map_or(rest.len(), |n| n.min(rest.len()));
    let Some(pause) = slow else {
        out.write_all(&rest[..end]).ok();
        out.flush().ok();
        return;
    };
    for piece in rest[..end].chunks(1000) {
        if out.write_all(piece).and_then(|()| out.flush()).is_err() {
            return;
        }
        thread::sleep(pause);
    }
}
