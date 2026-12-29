// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One network connection from its first byte to its last (ADR 0031): the request, the token, then the session.

use std::io::{Read, Write};
use std::net::{IpAddr, Shutdown, TcpStream};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::transport::MAX_MESSAGE_BYTES;
use tungstenite::handshake::server::write_response;

use super::Server;
use super::limits::Place;
use super::request::{self, Refusal, TOO_LARGE, UNAUTHORIZED};
use super::tls::Tls;
use super::tokens::SignedIn;
use super::transport::{Ended, Transport};
use super::writer::write_loop;
use crate::outbox::{Link, Outbox};
use crate::remote::Remote;
use crate::session::Peer;

/// From the connection to a complete `session.hello`, and what may come until then.
const HELLO_WITHIN: Duration = Duration::from_secs(10);
const HELLO_BYTES: usize = 64 * 1024;
const REQUEST_BYTES: usize = 16 * 1024;
/// Nothing at all for this long, not even an answer to the writer's pings: the client is gone.
const SILENCE: Duration = Duration::from_secs(90);
/// One write to a client that does not read.
const WRITE_WITHIN: Duration = Duration::from_secs(20);
const CHUNK: usize = 16 * 1024;

/// Reads the socket within the limits of who is not known yet.
struct Reader {
    socket: TcpStream,
    chunk: Vec<u8>,
    /// Until when and how much, while the client has not signed in.
    unknown: Option<(Instant, usize)>,
}

impl Reader {
    /// The next bytes; `None` at the end of the connection or of the client's time.
    fn next(&mut self) -> Option<&[u8]> {
        let wait = match self.unknown {
            Some((until, _)) => until.checked_duration_since(Instant::now())?,
            None => SILENCE,
        };
        self.socket
            .set_read_timeout(Some(wait.max(Duration::from_millis(1))))
            .ok()?;
        let count = self.socket.read(&mut self.chunk).ok()?;
        if let Some((_, left)) = &mut self.unknown {
            *left = left.checked_sub(count)?;
        }
        (count > 0).then(|| &self.chunk[..count])
    }

    /// Reads on and forgets, so that the last answer arrives: closing a socket with unread bytes throws it away.
    fn drain(&mut self, bytes: usize, within: Duration) {
        self.unknown = Some((Instant::now() + within, bytes));
        while self.next().is_some() {}
    }
}

fn lock(transport: &Mutex<Transport>) -> MutexGuard<'_, Transport> {
    transport.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The request up to its empty line, and the bytes after it.
type Head = (Vec<u8>, Vec<u8>);

/// One connection before its session: what reads, what writes and what lies between.
struct Line {
    reader: Reader,
    transport: Transport,
    socket: TcpStream,
    link: Arc<Link>,
}

impl Line {
    fn open(server: &Server, socket: TcpStream) -> Option<Line> {
        let _ = socket.set_nodelay(true);
        socket.set_write_timeout(Some(WRITE_WITHIN)).ok()?;
        let tls = match &server.tls {
            Some(config) => Some(Tls::new(config)?),
            None => None,
        };
        Some(Line {
            reader: Reader {
                socket: socket.try_clone().ok()?,
                chunk: vec![0; CHUNK],
                unknown: Some((Instant::now() + HELLO_WITHIN, HELLO_BYTES)),
            },
            transport: Transport::new(tls),
            link: Link::new(&socket).ok()?,
            socket,
        })
    }

    /// Sends what the transport has, before there is a writing thread.
    fn write(&mut self, last: bool) -> Option<()> {
        let wire = self.transport.take(last);
        self.socket.write_all(&wire).ok()
    }

    /// Reads the request; `None`: the connection is over.
    fn request(&mut self) -> Option<Result<Head, Refusal>> {
        let mut head = Vec::new();
        loop {
            let plain = self.transport.open(self.reader.next()?);
            // The answers of the TLS handshake, or the alert that ends it.
            self.write(false)?;
            let searched = head.len().saturating_sub(3);
            head.extend(plain?);
            let end = head[searched..].windows(4).position(|w| w == b"\r\n\r\n");
            let end = end.map(|at| searched + at + 4);
            if end.unwrap_or(head.len()) > REQUEST_BYTES {
                return Some(Err(TOO_LARGE));
            }
            if let Some(end) = end {
                let rest = head.split_off(end);
                return Some(Ok((head, rest)));
            }
        }
    }

    /// Reads and answers the request. Returns who signed in and the bytes that came after the request.
    fn enter(&mut self, server: &Server, address: IpAddr) -> Option<(SignedIn, Vec<u8>)> {
        let checked = self.request()?.and_then(|(head, rest)| {
            let asked = request::check(&head, &server.rules)?;
            Ok((asked, rest))
        });
        let refusal = match checked {
            Ok((asked, rest)) => {
                let tokens = &server.service.tokens;
                let signed = asked
                    .token
                    .and_then(|token| tokens.sign_in(&token, &self.link));
                if let Some(signed) = signed {
                    let mut answer = Vec::new();
                    write_response(&mut answer, &asked.response).ok()?;
                    self.transport.answer(&answer);
                    self.write(false)?;
                    self.transport.upgrade();
                    return Some((signed, rest));
                }
                let (count, wait) = server.delays.wrong(address, Instant::now());
                if count == 1 {
                    (server.log)(&format!("network: {address} has no valid token"));
                }
                thread::sleep(wait);
                UNAUTHORIZED
            }
            Err(refusal) => refusal,
        };
        self.transport.answer(refusal.answer().as_bytes());
        self.write(true)?;
        let _ = self.socket.shutdown(Shutdown::Write);
        self.reader.drain(HELLO_BYTES, Duration::from_secs(1));
        None
    }
}

/// Serves the client at `address` until it goes; `place` is its place among the connections.
pub(super) fn serve(server: &Server, mut place: Place, socket: TcpStream, address: IpAddr) {
    let Some(mut line) = Line::open(server, socket) else {
        return;
    };
    if !place.hold(&line.link) {
        return;
    }
    if let Some((signed, rest)) = line.enter(server, address) {
        (server.log)(&format!(
            "network: {address} signed in as `{}` ({})",
            signed.name,
            signed.grant.rights.name()
        ));
        let remote = Remote {
            token: signed.digest,
            grant: signed.grant.clone(),
            address,
        };
        session(server, &mut place, line, remote, rest);
    }
}

fn session(server: &Server, place: &mut Place, line: Line, remote: Remote, rest: Vec<u8>) {
    let Line {
        mut reader,
        transport,
        socket,
        link,
    } = line;
    let transport = Mutex::new(transport);
    let (sender, items) = mpsc::channel();
    let out = Outbox::network(sender, link.clone());
    let mut peer = Peer::open(&server.service, out.clone(), Some(remote));
    thread::scope(|scope| {
        let (between, ends) = (&transport, &link);
        let writing = thread::Builder::new()
            .name("network-writer".into())
            .spawn_scoped(scope, move || write_loop(socket, between, ends, &items));
        let Ok(writing) = writing else {
            return;
        };
        let ended = talk(place, &mut reader, &transport, &mut peer, &out, rest);
        drop(peer);
        if let Some(ended) = ended {
            lock(&transport).close(ended);
        }
        out.end();
        if ended == Some(Ended::TooLong) {
            let _ = writing.join();
            reader.drain(2 * MAX_MESSAGE_BYTES, Duration::from_secs(5));
        }
    });
}

/// Hands every message to the session until the connection ends; `None`: without a word from the client.
fn talk(
    place: &mut Place,
    reader: &mut Reader,
    transport: &Mutex<Transport>,
    peer: &mut Peer,
    out: &Outbox,
    rest: Vec<u8>,
) -> Option<Ended> {
    let mut plain = rest;
    loop {
        let (messages, ended) = lock(transport).messages(plain);
        out.flush();
        for message in messages {
            // Its token was removed meanwhile: nothing more is done for it.
            if out.ended() {
                return None;
            }
            peer.handle(message.trim());
            if peer.greeted() {
                place.signed_in();
                reader.unknown = None;
            }
        }
        if ended.is_some() {
            return ended;
        }
        let Some(wire) = reader.next() else {
            return (!peer.greeted()).then_some(Ended::Silent);
        };
        plain = lock(transport).open(wire)?;
    }
}
