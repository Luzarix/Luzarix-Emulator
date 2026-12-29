// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The per-instance key from the host, on console port 13 (board channel `luzarix-agent-key`).
//!
//! The agent writes `KEY?` and the host answers `KEY <64 hex digits>`; the request repeats until an
//! answer comes, so the agent may start before the host side and may restart at any time.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

const KEY_BYTES: usize = 32;

fn raw_mode(console: &File) {
    // SAFETY: termios is plain data filled by tcgetattr; failures leave the console as it is.
    unsafe {
        let mut termios: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(console.as_raw_fd(), &mut termios) == 0 {
            libc::cfmakeraw(&mut termios);
            libc::tcsetattr(console.as_raw_fd(), libc::TCSANOW, &termios);
        }
    }
}

fn readable(console: &File, timeout: Duration) -> bool {
    let mut poll = libc::pollfd { fd: console.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // SAFETY: one pollfd that outlives the call.
    unsafe { libc::poll(&mut poll, 1, timeout.as_millis() as libc::c_int) > 0 }
}

fn ask(console: &mut File) -> Option<Vec<u8>> {
    console.write_all(b"KEY?\n").ok()?;
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while readable(console, Duration::from_secs(2)) {
        if console.read(&mut byte).ok()? == 0 {
            return None;
        }
        if byte[0] == b'\n' {
            let text = String::from_utf8_lossy(&line).trim().to_owned();
            if let Some(hex) = text.strip_prefix("KEY ") {
                return crate::auth::unhex(hex).filter(|key| key.len() == KEY_BYTES);
            }
            line.clear();
        } else if line.len() < 256 {
            line.push(byte[0]);
        }
    }
    None
}

pub fn wait_for_key(path: &str) -> Vec<u8> {
    loop {
        match OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY).open(path) {
            Ok(mut console) => {
                raw_mode(&console);
                for _ in 0..30 {
                    if let Some(key) = ask(&mut console) {
                        return key;
                    }
                }
            }
            Err(error) => crate::log(&format!("{path}: {error}")),
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}
