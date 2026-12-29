// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The writing thread of a network connection: the only one that writes to the socket once the session began, so what the
//! transport hands out keeps its order.

use std::io::Write;
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::transport::Transport;
use crate::outbox::{Link, Outgoing};

const PING_EVERY: Duration = Duration::from_secs(30);

pub(super) fn write_loop(
    mut socket: TcpStream,
    transport: &Mutex<Transport>,
    link: &Link,
    items: &Receiver<Outgoing>,
) {
    let mut next_ping = Instant::now() + PING_EVERY;
    loop {
        let wait = next_ping.saturating_duration_since(Instant::now());
        let (mut line, mut last) = (None, false);
        match items.recv_timeout(wait) {
            Ok(Outgoing::Line(text)) => line = Some(text),
            Ok(Outgoing::Flush) => link.flushed(),
            Ok(Outgoing::End) | Err(RecvTimeoutError::Disconnected) => last = true,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let wire = {
            let mut transport = transport.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(line) = &line {
                transport.text(line.trim_end());
            }
            // On its own clock: a client that only gets events still has to show that it is there.
            if Instant::now() >= next_ping {
                next_ping = Instant::now() + PING_EVERY;
                transport.ping();
            }
            transport.take(last)
        };
        if socket.write_all(&wire).is_err() {
            link.end();
            return;
        }
        if let Some(line) = line {
            link.sent(line.len());
        }
        if last {
            let _ = socket.shutdown(Shutdown::Write);
            return;
        }
    }
}
