// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The per-instance agent key on console port 13 (board channel `luzarix-agent-key`): the agent asks `KEY?`,
//! the host answers `KEY <64 hex>`. The key lives only in this process and the guest.

use std::fmt;
use std::io::{self, Read, Write};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use luz_platform::lines::{Line, LineReader};

use crate::hmac::to_hex;
use crate::link::Link;

/// The console port of the key channel (`hvc13`).
pub const KEY_PORT: u32 = 13;
/// How long the key server waits for crosvm's console pipe.
const PIPE_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_REQUEST_BYTES: usize = 1024;

/// 32 random bytes shared with the guest's agent for one run of the device.
#[derive(Clone, PartialEq, Eq)]
pub struct AgentKey([u8; 32]);

impl AgentKey {
    /// A key from the system's random source.
    pub fn generate() -> io::Result<AgentKey> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
        Ok(AgentKey(bytes))
    }

    pub fn from_bytes(bytes: [u8; 32]) -> AgentKey {
        AgentKey(bytes)
    }

    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The line that answers `KEY?`.
    fn answer(&self) -> String {
        format!("KEY {}\n", to_hex(&self.0))
    }

    /// Answers key requests on the console pipe `pipe_name` (crosvm is its server) on a thread of its own,
    /// until the pipe ends; a pipe that does not appear in 120 s ends the thread.
    pub fn serve(&self, pipe_name: &str) -> io::Result<JoinHandle<()>> {
        let key = self.clone();
        let name = pipe_name.to_string();
        thread::Builder::new()
            .name("agent-key".to_string())
            .spawn(move || {
                if let Ok(link) = Link::pipe(&name, PIPE_TIMEOUT) {
                    let (reader, writer, _closer) = link.into_parts();
                    key.answer_requests(reader, writer);
                }
            })
    }

    /// Answers every `KEY?` line of `reader` on `writer`; returns when `reader` ends.
    pub fn answer_requests(&self, reader: impl Read, mut writer: impl Write) {
        let answer = self.answer();
        let mut reader = LineReader::new(reader, MAX_REQUEST_BYTES);
        while let Ok(Some(line)) = reader.next_line() {
            if matches!(line, Line::Message(line) if line.trim_ascii() == b"KEY?") {
                // A failed write shows as the end of the pipe at the next read.
                let _ = writer.write_all(answer.as_bytes());
            }
        }
    }
}

/// Never prints the key.
impl fmt::Debug for AgentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AgentKey(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_requests_get_the_key() {
        let key = AgentKey::from_bytes([0xab; 32]);
        let mut answers = Vec::new();
        key.answer_requests(&b"hello\nKEY?\r\n KEY? \nKEY"[..], &mut answers);
        let expected = format!("KEY {}\n", "ab".repeat(32));
        assert_eq!(String::from_utf8(answers).unwrap(), expected.repeat(2));
    }

    #[test]
    fn keys_differ_and_do_not_print() {
        let one = AgentKey::generate().unwrap();
        let two = AgentKey::generate().unwrap();
        assert_ne!(one, two);
        assert_eq!(format!("{one:?}"), "AgentKey(..)");
    }
}
