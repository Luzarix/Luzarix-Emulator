// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One network connection in memory: TLS and WebSocket frames between the bytes of the socket and the messages. No
//! socket is touched here, so the lock around it is never held while a client reads slowly.

use std::io::{self, Read, Write};

use luz_api::transport::MAX_MESSAGE_BYTES;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, Role, WebSocketConfig};
use tungstenite::{Bytes, Error, Message, Utf8Bytes, WebSocket};

use super::tls::Tls;

const READ_BUFFER: usize = 8 * 1024;
/// Answers to pings that wait for the writer. A client that pings and does not read would fill the memory with them
/// for as long as one write may take; what the service itself sends is counted by the outbox.
const MAX_UNSENT_ANSWERS: usize = 256 * 1024;

/// What the frames are read from and written to.
#[derive(Default)]
struct Memory {
    incoming: Vec<u8>,
    taken: usize,
    outgoing: Vec<u8>,
}

impl Read for Memory {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = &self.incoming[self.taken..];
        if left.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let count = left.len().min(buffer.len());
        buffer[..count].copy_from_slice(&left[..count]);
        self.taken += count;
        Ok(count)
    }
}

impl Write for Memory {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.outgoing.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Why no more messages come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ended {
    /// The client closed the connection.
    Closed,
    TooLong,
    /// Not text, or not what RFC 6455 allows.
    Protocol,
    /// It pings and does not read the answers.
    Pinging,
    /// No `session.hello` in time.
    Silent,
}

impl Ended {
    fn frame(self) -> CloseFrame {
        let (code, reason) = match self {
            Ended::Closed => (CloseCode::Normal, ""),
            Ended::TooLong => (CloseCode::Size, "a message has at most 4 MiB"),
            Ended::Protocol => (CloseCode::Protocol, "one JSON-RPC message per text frame"),
            Ended::Pinging => (CloseCode::Policy, "the answers to the pings are not read"),
            Ended::Silent => (CloseCode::Policy, "session.hello did not come in time"),
        };
        CloseFrame {
            code,
            reason: Utf8Bytes::from_static(reason),
        }
    }
}

/// Before the request was answered `frames` is `None`, and plain bytes go out as they are.
pub(super) struct Transport {
    tls: Option<Tls>,
    frames: Option<WebSocket<Memory>>,
    plain: Vec<u8>,
}

impl Transport {
    pub(super) fn new(tls: Option<Tls>) -> Transport {
        Transport {
            tls,
            frames: None,
            plain: Vec::new(),
        }
    }

    /// What the bytes of the socket say; `None`: the connection is over.
    pub(super) fn open(&mut self, wire: &[u8]) -> Option<Vec<u8>> {
        let Some(tls) = &mut self.tls else {
            return Some(wire.to_vec());
        };
        let mut plain = Vec::new();
        tls.open(wire, &mut plain).then_some(plain)
    }

    /// Queues an HTTP answer.
    pub(super) fn answer(&mut self, bytes: &[u8]) {
        self.plain.extend_from_slice(bytes);
    }

    /// The request was accepted: from now on frames.
    pub(super) fn upgrade(&mut self) {
        let config = WebSocketConfig::default()
            .read_buffer_size(READ_BUFFER)
            .write_buffer_size(0)
            .max_message_size(Some(MAX_MESSAGE_BYTES))
            .max_frame_size(Some(MAX_MESSAGE_BYTES));
        let frames = WebSocket::from_raw_socket(Memory::default(), Role::Server, Some(config));
        self.frames = Some(frames);
    }

    /// The messages that `plain` completes, and why there will be no more of them.
    pub(super) fn messages(&mut self, plain: Vec<u8>) -> (Vec<Utf8Bytes>, Option<Ended>) {
        let mut messages = Vec::new();
        let Some(frames) = &mut self.frames else {
            return (messages, Some(Ended::Protocol));
        };
        let memory = frames.get_mut();
        memory.incoming = plain;
        memory.taken = 0;
        let ended = loop {
            match frames.read() {
                Ok(Message::Text(text)) => messages.push(text),
                Ok(Message::Ping(_)) if frames.get_ref().outgoing.len() > MAX_UNSENT_ANSWERS => {
                    break Some(Ended::Pinging);
                }
                Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {}
                Ok(Message::Close(_)) => {
                    let _ = frames.flush();
                    break Some(Ended::Closed);
                }
                Ok(Message::Binary(_)) => break Some(Ended::Protocol),
                Err(Error::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => break None,
                Err(Error::Capacity(_)) => break Some(Ended::TooLong),
                Err(Error::ConnectionClosed | Error::AlreadyClosed) => break Some(Ended::Closed),
                Err(_) => break Some(Ended::Protocol),
            }
        };
        (messages, ended)
    }

    pub(super) fn text(&mut self, text: &str) {
        self.send(Message::text(text));
    }

    pub(super) fn ping(&mut self) {
        self.send(Message::Ping(Bytes::new()));
    }

    fn send(&mut self, message: Message) {
        if let Some(frames) = &mut self.frames {
            // Fails only after the connection was closed; then nobody waits for it.
            let _ = frames.send(message);
        }
    }

    /// Says goodbye: the reason as a close frame, then the end of TLS.
    pub(super) fn close(&mut self, ended: Ended) {
        if let Some(frames) = &mut self.frames {
            let _ = frames.close(Some(ended.frame()));
        }
    }

    /// Everything that has to go to the socket now; `last`: nothing comes after it.
    pub(super) fn take(&mut self, last: bool) -> Vec<u8> {
        let mut plain = std::mem::take(&mut self.plain);
        if let Some(frames) = &mut self.frames {
            plain.append(&mut frames.get_mut().outgoing);
        }
        let Some(tls) = &mut self.tls else {
            return plain;
        };
        let mut wire = tls.seal(&plain);
        if last {
            tls.close();
            wire.extend(tls.seal(&[]));
        }
        wire
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ping of a client with 125 bytes; its mask of zeros changes nothing.
    fn ping() -> Vec<u8> {
        let mut frame = vec![0x89, 0x80 | 125, 0, 0, 0, 0];
        frame.extend([7; 125]);
        frame
    }

    #[test]
    fn unread_answers_to_pings_are_bounded() {
        let mut transport = Transport::new(None);
        transport.upgrade();
        let some = ping().repeat(100);
        for _ in 0..100 {
            assert_eq!(transport.messages(some.clone()).1, None);
            assert!(transport.take(false).len() >= 100 * 127, "answered");
        }
        let ended = (0..100).find_map(|_| transport.messages(some.clone()).1);
        assert_eq!(ended, Some(Ended::Pinging));
        assert!(transport.take(false).len() < MAX_UNSENT_ANSWERS + 1024);
    }
}
