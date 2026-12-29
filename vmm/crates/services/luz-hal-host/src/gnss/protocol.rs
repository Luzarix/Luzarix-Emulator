// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The console protocol of the guest GNSS HAL: it writes `CMD_GET_LOCATION` (hvc7) or
//! `CMD_GET_RAWMEASUREMENT` (hvc6) and reads an answer up to the end mark `\n\n\n\n`.

use std::io::{self, Read, Write};

pub const END_MARK: &[u8] = b"\n\n\n\n";
const PREFIX: &[u8] = b"CMD_GET_";
const LOCATION: &[u8] = b"CMD_GET_LOCATION";
const MEASUREMENT: &[u8] = b"CMD_GET_RAWMEASUREMENT";

/// A request of the HAL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Location,
    Measurement,
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Takes the complete requests out of `pending`; a request still arriving stays.
pub fn take_requests(pending: &mut Vec<u8>) -> Vec<Request> {
    let mut found = Vec::new();
    while let Some(start) = find(pending, PREFIX) {
        let rest = &pending[start..];
        let matched = [
            (LOCATION, Request::Location),
            (MEASUREMENT, Request::Measurement),
        ]
        .into_iter()
        .find(|(name, _)| rest.starts_with(name));
        match matched {
            Some((name, request)) => {
                pending.drain(..start + name.len());
                found.push(request);
            }
            None if rest.len() < MEASUREMENT.len() => break,
            None => {
                pending.drain(..start + PREFIX.len());
            }
        }
    }
    found
}

/// Serves one port until the guest closes it: every request gets `answer(request)` and the end mark.
pub fn serve(
    mut reader: impl Read,
    mut writer: impl Write,
    mut answer: impl FnMut(Request) -> String,
) -> io::Result<()> {
    let mut pending = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        // A blocking read: the HAL waits only 20 ms for the answer and then closes the port.
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        pending.extend_from_slice(&buffer[..count]);
        for request in take_requests(&mut pending) {
            let mut bytes = answer(request).into_bytes();
            bytes.extend_from_slice(END_MARK);
            writer.write_all(&bytes)?;
        }
    }
}
