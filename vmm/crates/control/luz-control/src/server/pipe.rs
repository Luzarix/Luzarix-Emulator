// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The named-pipe transport (`docs/lvmp.md`, "Transport"): `\\.\pipe\luzarix-vm-<uuid>`, the current user only,
//! several clients, a reader and a writer thread per connection.
//!
//! The reader answers `session.hello` in line; after it each request runs on its own thread (up to
//! [`CALLS_IN_FLIGHT`] per connection, beyond that in line), so a slow method never holds the others and responses
//! may come in any order.

use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use luz_platform::pipe::{PipeListener, PipeStream, PipeWriter};

use super::{Connection, Server};
use crate::protocol::MAX_MESSAGE_BYTES;
use luz_platform::lines::{Line, LineReader};

/// Requests of one connection that run at once on their own threads.
pub const CALLS_IN_FLIGHT: usize = 16;

/// Serves `server` on the pipe `name` until the process ends. Fails when the pipe cannot be created (another
/// server owns the name).
pub fn serve_pipe(server: &Server, name: &str) -> io::Result<JoinHandle<()>> {
    let mut listener = PipeListener::bind(name)?;
    let server = server.clone();
    thread::Builder::new()
        .name("lvmp-accept".into())
        .spawn(move || {
            loop {
                match listener.accept() {
                    Ok(stream) => {
                        let server = server.clone();
                        let spawned = thread::Builder::new()
                            .name("lvmp-client".into())
                            .spawn(move || serve_stream(&server, stream));
                        if spawned.is_err() {
                            thread::sleep(Duration::from_millis(100));
                        }
                    }
                    Err(_) => thread::sleep(Duration::from_secs(1)),
                }
            }
        })
}

/// Serves one client until it goes.
fn serve_stream(server: &Server, stream: PipeStream) {
    let Ok((reader, writer)) = stream.split() else {
        return;
    };
    let (connection, outbox) = server.connect();
    let connection = Arc::new(connection);
    let writing_server = server.clone();
    let writing = thread::Builder::new()
        .name("lvmp-write".into())
        .spawn(move || write_lines(&writing_server, writer, &outbox));
    let in_flight = Arc::new(AtomicUsize::new(0));
    let mut lines = LineReader::new(reader, MAX_MESSAGE_BYTES);
    while let Ok(Some(line)) = lines.next_line() {
        let alive = match line {
            Line::TooLong(bytes) => connection.send(connection.refuse_too_long(bytes)),
            Line::Message(message) => dispatch(&connection, &in_flight, message),
        };
        if !alive {
            break;
        }
    }
    // The writer ends once the last running call drops its handle of the connection.
    drop(connection);
    if let Ok(writing) = writing {
        let _ = writing.join();
    }
}

fn dispatch(connection: &Arc<Connection>, in_flight: &Arc<AtomicUsize>, message: Vec<u8>) -> bool {
    if !connection.greeted() || in_flight.load(Ordering::Acquire) >= CALLS_IN_FLIGHT {
        return connection.receive(&message);
    }
    in_flight.fetch_add(1, Ordering::AcqRel);
    let message = Arc::new(message);
    let (call_connection, call_in_flight, call_message) =
        (connection.clone(), in_flight.clone(), message.clone());
    let spawned = thread::Builder::new()
        .name("lvmp-call".into())
        .spawn(move || {
            call_connection.receive(&call_message);
            call_in_flight.fetch_sub(1, Ordering::AcqRel);
        });
    if spawned.is_err() {
        // No thread to spare: the request runs in line.
        in_flight.fetch_sub(1, Ordering::AcqRel);
        return connection.receive(&message);
    }
    true
}

fn write_lines(server: &Server, mut writer: PipeWriter, lines: &Receiver<String>) {
    for line in lines {
        let written = writer.write_all(line.as_bytes());
        server.written();
        if written.is_err() {
            break;
        }
    }
    lines.try_iter().for_each(|_| server.written());
    writer.close();
}
