// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Whether ADB's service in the guest still takes a connection (ADR 0046), over the bridge's own path. The link alone
//! opens without the guest (crosvm holds it until the guest accepts), so the probe greets as an ADB host does and waits
//! for the first byte of the reply; it authenticates nothing and asks for nothing. A guest that closes the link instead
//! has no ADB service there (it is switched off, say), but its kernel lives.

use std::io::{Read, Write};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use luz_agent::Connector;

/// What the probe found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Answered,
    Silent,
    /// The guest closed the link: ADB's service does not run there, its kernel does.
    Closed,
    /// No place is free on the path: crosvm serves 16 ADB clients at once (patch 0026; one before pack 0.2.15).
    Taken,
}

/// The ADB greeting: `CNXN`, protocol version, largest payload, `host::`.
fn greeting() -> Vec<u8> {
    let payload = b"host::\0";
    let command = u32::from_le_bytes(*b"CNXN");
    let sum: u32 = payload.iter().map(|byte| u32::from(*byte)).sum();
    let words = [
        command,
        0x0100_0001,
        256 * 1024,
        payload.len() as u32,
        sum,
        !command,
    ];
    let mut message: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    message.extend_from_slice(payload);
    message
}

/// Opens one link, greets and waits up to `timeout` for a reply.
pub fn probe(guest: &dyn Connector, timeout: Duration) -> Answer {
    let Ok(link) = guest.open(timeout) else {
        return Answer::Taken;
    };
    let (mut reader, mut writer, closer) = link.into_parts();
    let (sender, replies) = mpsc::channel();
    let reading = thread::Builder::new()
        .name("adb-probe".to_string())
        .spawn(move || {
            let mut byte = [0u8; 1];
            let _ = sender.send(matches!(reader.read(&mut byte), Ok(1)));
        });
    if reading.is_err() || writer.write_all(&greeting()).is_err() {
        closer();
        return Answer::Taken;
    }
    let answer = replies.recv_timeout(timeout);
    // A cancel lands only on a read already pending: ask again until the reader has ended.
    for _ in 0..100 {
        closer();
        if reading.as_ref().is_ok_and(thread::JoinHandle::is_finished) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    match answer {
        Ok(true) => Answer::Answered,
        Ok(false) => Answer::Closed,
        Err(_) => Answer::Silent,
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::Mutex;

    use luz_agent::Link;

    use super::*;

    /// A guest whose link gives `reply`, or nothing until the link is closed; `None` refuses the link.
    struct Guest(Option<&'static [u8]>, bool);

    struct Replies(mpsc::Receiver<Vec<u8>>);

    impl Read for Replies {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let chunk = self.0.recv().unwrap_or_default();
            let count = chunk.len().min(buf.len());
            buf[..count].copy_from_slice(&chunk[..count]);
            Ok(count)
        }
    }

    impl Connector for Guest {
        fn open(&self, _timeout: Duration) -> io::Result<Link> {
            let reply = self
                .0
                .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))?;
            let (sender, receiver) = mpsc::channel();
            if self.1 {
                let _ = sender.send(reply.to_vec());
            }
            let closing = Mutex::new(sender);
            Ok(Link::new(
                Box::new(Replies(receiver)),
                Box::new(io::sink()),
                Box::new(move || {
                    let _ = closing.lock().unwrap().send(Vec::new());
                }),
            ))
        }
    }

    #[test]
    fn a_reply_no_reply_a_closed_and_a_taken_path() {
        // Only silence takes the whole time; the others end at once, however busy the computer is.
        let (short, long) = (Duration::from_millis(200), Duration::from_secs(20));
        assert_eq!(probe(&Guest(Some(b"AUTH"), true), long), Answer::Answered);
        assert_eq!(probe(&Guest(Some(b""), false), short), Answer::Silent);
        assert_eq!(probe(&Guest(Some(b""), true), long), Answer::Closed);
        assert_eq!(probe(&Guest(None, false), long), Answer::Taken);
        assert_eq!(greeting().len(), 24 + 7);
    }
}
