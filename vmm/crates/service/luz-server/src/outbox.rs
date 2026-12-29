// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What goes out on one connection: lines for its writer thread. A network connection has a bound on what waits there and
//! can be ended from any thread.

use std::io;
use std::net::{Shutdown, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;

/// Bytes that may wait for a network client that does not read; more ends its connection.
const MAX_QUEUED: usize = 64 * 1024 * 1024;

/// One item for the writer thread.
pub enum Outgoing {
    /// One message with its `\n`.
    Line(String),
    /// The transport has something to send by itself (an answer to a ping, TLS).
    Flush,
    /// The last item: what came before is still sent.
    End,
}

/// The socket of a network connection as the rest of the service sees it.
pub struct Link {
    socket: TcpStream,
    ended: AtomicBool,
    queued: AtomicUsize,
    flushing: AtomicBool,
}

impl Link {
    pub fn new(socket: &TcpStream) -> io::Result<Arc<Link>> {
        Ok(Arc::new(Link {
            socket: socket.try_clone()?,
            ended: AtomicBool::new(false),
            queued: AtomicUsize::new(0),
            flushing: AtomicBool::new(false),
        }))
    }

    /// Ends the connection at once: both of its threads stop, nothing more it sent is looked at.
    pub fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
        let _ = self.socket.shutdown(Shutdown::Both);
    }

    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::SeqCst)
    }

    /// The writer sent a line of `bytes`.
    pub fn sent(&self, bytes: usize) {
        self.queued.fetch_sub(bytes, Ordering::Relaxed);
    }

    /// The writer looks at the transport now: a later [`Outbox::flush`] counts again.
    pub fn flushed(&self) {
        self.flushing.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone)]
pub struct Outbox {
    sender: Sender<Outgoing>,
    link: Option<Arc<Link>>,
}

impl Outbox {
    /// Of the user's own pipe.
    pub fn local(sender: Sender<Outgoing>) -> Outbox {
        Outbox { sender, link: None }
    }

    pub fn network(sender: Sender<Outgoing>, link: Arc<Link>) -> Outbox {
        Outbox {
            sender,
            link: Some(link),
        }
    }

    /// Queues one message; a network client with too much waiting loses its connection instead.
    pub fn line(&self, text: String) {
        if let Some(link) = &self.link {
            let waiting = link.queued.fetch_add(text.len(), Ordering::Relaxed) + text.len();
            if waiting > MAX_QUEUED {
                link.end();
                return;
            }
        }
        let _ = self.sender.send(Outgoing::Line(text));
    }

    /// Asks the writer to send what the transport has; asked again before it did, once is enough.
    pub fn flush(&self) {
        let waiting = self
            .link
            .as_ref()
            .is_some_and(|link| link.flushing.swap(true, Ordering::SeqCst));
        if !waiting {
            let _ = self.sender.send(Outgoing::Flush);
        }
    }

    /// Whether the network connection was ended meanwhile.
    pub fn ended(&self) -> bool {
        self.link.as_ref().is_some_and(|link| link.ended())
    }

    /// Nothing comes after this.
    pub fn end(&self) {
        let _ = self.sender.send(Outgoing::End);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::mpsc;

    #[test]
    fn a_client_that_does_not_read_is_ended() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let link = Link::new(&socket).unwrap();
        let (sender, receiver) = mpsc::channel();
        let out = Outbox::network(sender, link.clone());
        let megabyte = "x".repeat(1024 * 1024);
        for _ in 0..64 {
            out.line(megabyte.clone());
        }
        assert!(!link.ended());
        link.sent(megabyte.len());
        out.line(megabyte.clone());
        assert!(!link.ended(), "one was sent, one fits again");
        out.line("x".into());
        assert!(link.ended());
        assert_eq!(receiver.try_iter().count(), 65);
        out.flush();
        out.flush();
        assert_eq!(receiver.try_iter().count(), 1);
    }
}
