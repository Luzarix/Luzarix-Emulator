// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the device sends, read ahead of the decoder.
//!
//! crosvm hands on the packets of a connection one after another, and the device's word that it has room for the next picture
//! is one of them: it waits behind a unit nobody has read. A side that stops reading while it writes a picture would wait for
//! ever. So a thread of its own always reads.

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::wire::{self, Asked};

/// A device sends the next units only when it got pictures for the first ones, so far less than this waits.
const MOST_WAITING: usize = 64 << 20;

type Message = io::Result<(Asked, Vec<u8>)>;

pub struct Intake {
    messages: Receiver<Message>,
    /// Bytes of the units that wait.
    waiting: Arc<AtomicUsize>,
}

impl Intake {
    pub fn start(from: impl Read + Send + 'static) -> io::Result<Intake> {
        let (to, messages) = mpsc::channel();
        let waiting = Arc::new(AtomicUsize::new(0));
        let counted = waiting.clone();
        let thread = thread::Builder::new().name("video-intake".into());
        thread.spawn(move || read_all(from, &to, &counted))?;
        Ok(Intake { messages, waiting })
    }

    /// The next message with the bytes of its unit. `None`: the device closed the connection.
    pub fn next(&mut self) -> io::Result<Option<(Asked, Vec<u8>)>> {
        let Ok(message) = self.messages.recv() else {
            return Ok(None);
        };
        let (asked, unit) = message?;
        self.waiting.fetch_sub(unit.len(), Ordering::Relaxed);
        Ok(Some((asked, unit)))
    }

    /// Throws away what still comes, until the device closes the connection.
    pub fn finish(mut self) {
        while let Ok(Some(_)) = self.next() {}
    }
}

fn read_all(mut from: impl Read, to: &Sender<Message>, waiting: &AtomicUsize) {
    loop {
        let mut unit = Vec::new();
        let message = match wire::read(&mut from, &mut unit) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return,
            read => read.and_then(|asked| {
                let now = waiting.fetch_add(unit.len(), Ordering::Relaxed) + unit.len();
                if now <= MOST_WAITING {
                    return Ok((asked, unit));
                }
                let megabytes = MOST_WAITING >> 20;
                Err(io::Error::other(format!(
                    "more than {megabytes} MB of a video wait to be decoded"
                )))
            }),
        };
        let last = message.is_err();
        if to.send(message).is_err() || last {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn unit(size: usize) -> Vec<u8> {
        let mut bytes = vec![1, 0, 0, 0];
        bytes.extend((size as u32).to_le_bytes());
        bytes.resize(24 + size, 0);
        bytes
    }

    #[test]
    fn a_closed_connection_is_the_end() {
        let mut cut = unit(3);
        cut.extend([1, 0, 0]);
        let mut intake = Intake::start(io::Cursor::new(cut)).unwrap();
        assert_eq!(intake.next().unwrap().unwrap().1, [0; 3]);
        assert!(intake.next().unwrap().is_none());
    }

    #[test]
    fn a_device_that_never_waits_is_refused() {
        let endless = io::Cursor::new(unit(wire::LONGEST_UNIT)).chain(io::Cursor::new(unit(1)));
        let endless = endless.chain(io::Cursor::new(unit(wire::LONGEST_UNIT).repeat(4)));
        let (to, messages) = mpsc::channel();
        read_all(endless, &to, &AtomicUsize::new(0));
        drop(to);
        let read: Vec<Message> = messages.iter().collect();
        assert_eq!(read.len(), 5);
        assert!(read[..4].iter().all(Result::is_ok) && read[4].is_err());
    }
}
