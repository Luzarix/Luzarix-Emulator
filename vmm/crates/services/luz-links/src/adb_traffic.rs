// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whether a client works with the device over ADB (ADR 0030): the runtime gives an idle device less, and a scenario
//! that uses nothing but ADB must keep its speed.
//!
//! An ADB connection is open all the time, and a `logcat` that somebody left running sends without end: neither is
//! work. A client works when it opens a service or sends data ([`Commands`]: the messages `OPEN` and `WRTE`; `OKAY`
//! only acknowledges what came), or when the device sends much ([`Bulk`]: `adb pull`, a screen recording).

use std::time::{Duration, Instant};

const HEADER: usize = 24;
/// Where a message's payload length is in its header.
const LENGTH_AT: usize = 12;
const WINDOW: Duration = Duration::from_secs(1);
/// In one window: far above a busy `logcat`, far below a file transfer.
const BULK_BYTES: usize = 1024 * 1024;

/// Reads the client's messages: a header of 24 bytes (command, two arguments, payload length, two checks), then the
/// payload.
#[derive(Default)]
pub struct Commands {
    header: Vec<u8>,
    payload_left: usize,
}

impl Commands {
    /// Whether a message that begins in `data` (or ended its header there) is a command.
    pub fn read(&mut self, mut data: &[u8]) -> bool {
        let mut found = false;
        while !data.is_empty() {
            if self.payload_left > 0 {
                let passed = self.payload_left.min(data.len());
                self.payload_left -= passed;
                data = &data[passed..];
                continue;
            }
            let taken = (HEADER - self.header.len()).min(data.len());
            self.header.extend_from_slice(&data[..taken]);
            data = &data[taken..];
            if self.header.len() == HEADER {
                found |= matches!(&self.header[..4], b"OPEN" | b"WRTE");
                self.payload_left = self.length();
                self.header.clear();
            }
        }
        found
    }

    fn length(&self) -> usize {
        let bytes = &self.header[LENGTH_AT..LENGTH_AT + 4];
        let little_endian = bytes.iter().rev();
        little_endian.fold(0, |length, byte| (length << 8) | usize::from(*byte))
    }
}

/// Counts what the device sends, a second at a time.
#[derive(Default)]
pub struct Bulk {
    since: Option<Instant>,
    bytes: usize,
}

impl Bulk {
    /// Whether the device sent much in the current second, with `count` more bytes at `now`.
    pub fn add(&mut self, count: usize, now: Instant) -> bool {
        if self.since.is_none_or(|since| now - since >= WINDOW) {
            self.since = Some(now);
            self.bytes = 0;
        }
        self.bytes += count;
        self.bytes >= BULK_BYTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(command: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut bytes = command.to_vec();
        bytes.extend([0; 8]);
        bytes.extend(u32::try_from(payload.len()).unwrap().to_le_bytes());
        bytes.extend([0; 8]);
        bytes.extend(payload);
        bytes
    }

    #[test]
    fn opening_a_service_and_sending_data_is_work_and_acknowledging_is_not() {
        let mut commands = Commands::default();
        assert!(!commands.read(&message(b"CNXN", b"host::features=shell_v2")));
        assert!(!commands.read(&message(b"OKAY", b"")));
        assert!(commands.read(&message(b"OPEN", b"shell,v2:input tap 1 2\0")));
        assert!(!commands.read(&message(b"OKAY", &[0; 4])));
        assert!(commands.read(&message(b"WRTE", b"ls\n")));
        assert!(!commands.read(&message(b"CLSE", b"")));
    }

    #[test]
    fn messages_are_found_however_the_stream_is_cut() {
        // The payload of an acknowledgement that looks like a command is not one.
        let quiet = message(b"OKAY", &message(b"OPEN", b"x"));
        let stream = [quiet.clone(), message(b"WRTE", &[7; 300]), quiet].concat();
        for size in [1, 5, 23, 24, 25, 100, 4096] {
            let mut commands = Commands::default();
            let found = stream.chunks(size).filter(|part| commands.read(part));
            assert_eq!(found.count(), 1, "pieces of {size}");
        }
    }

    #[test]
    fn a_file_is_much_and_a_log_is_not() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut bulk = Bulk::default();
        assert!((0..100).all(|n| !bulk.add(20_000, at(n * 50))), "400 kB/s");
        assert!((0..100).any(|n| bulk.add(64 * 1024, at(6000 + n * 10))));
        assert!(!bulk.add(100, at(9000)), "a new second");
    }
}
