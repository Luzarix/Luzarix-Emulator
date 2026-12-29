// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The ADB bridge: `127.0.0.1:<port>` to the guest's adbd on vsock 5555 through a host-initiated vsock
//! connection (crosvm patch 0003: `\\.\pipe\<guid>\vsock-connect-5555`), several clients at once (patch 0026).
//! Loopback only (conflict register row 2). It tells the runtime when a client works with the device ([`crate::adb_traffic`]).

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use luz_agent::{Connector, Link, PipeConnector};

use crate::adb_traffic::{Bulk, Commands};

/// The guest port of adbd.
pub const ADB_GUEST_PORT: u32 = 5555;
const PIPE_TIMEOUT: Duration = Duration::from_secs(10);
const CHUNK: usize = 64 * 1024;

/// Called when a client works with the device over ADB.
pub type OnUse = Arc<dyn Fn() + Send + Sync>;

/// Listens on `127.0.0.1:tcp_port` and bridges every client to the guest's port `guest_port`.
pub fn start(
    pipe_prefix: &str,
    guest_port: u32,
    tcp_port: u16,
    on_use: OnUse,
) -> io::Result<JoinHandle<()>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, tcp_port))
        .map_err(|error| io::Error::new(error.kind(), refused(tcp_port, &error)))?;
    serve(
        listener,
        Arc::new(PipeConnector::vsock(pipe_prefix, guest_port)),
        on_use,
    )
}

/// The device keeps its port, so that clients find it: whoever has the port now has to give it back.
fn refused(port: u16, error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::AddrInUse {
        return format!(
            "another program uses the ADB port {port} of this device: close that program and start the device again"
        );
    }
    format!("the ADB port {port} of this device cannot be opened: {error}")
}

/// Bridges every client of `listener` to a new link of `guest`.
pub fn serve(
    listener: TcpListener,
    guest: Arc<dyn Connector>,
    on_use: OnUse,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("adb-bridge".to_string())
        .spawn(move || {
            for client in listener.incoming() {
                let Ok(client) = client else { continue };
                let (guest, on_use) = (Arc::clone(&guest), Arc::clone(&on_use));
                let _ = thread::Builder::new()
                    .name("adb-pump".to_string())
                    .spawn(move || match guest.open(PIPE_TIMEOUT) {
                        Ok(link) => pump(client, link, &on_use),
                        Err(_) => drop(client),
                    });
            }
        })
}

#[path = "adb_probe.rs"]
mod reachable;
pub use reachable::{Answer, probe};

/// Copies until either side ends; `used` says of each piece whether a client works with the device.
fn copy(
    mut from: impl Read,
    mut to: impl Write,
    mut used: impl FnMut(&[u8]) -> bool,
    on_use: &OnUse,
) {
    let mut buffer = vec![0u8; CHUNK];
    loop {
        match from.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(count) => {
                if used(&buffer[..count]) {
                    on_use();
                }
                if to.write_all(&buffer[..count]).is_err() {
                    return;
                }
            }
        }
    }
}

/// Moves bytes both ways until either side ends, then ends both.
fn pump(client: TcpStream, link: Link, on_use: &OnUse) {
    let (reader, writer, closer) = link.into_parts();
    let Ok(to_client) = client.try_clone() else {
        return;
    };
    let done = Arc::new(AtomicBool::new(false));
    let (finished, on_bulk) = (Arc::clone(&done), Arc::clone(on_use));
    let down = thread::Builder::new()
        .name("adb-down".to_string())
        .spawn(move || {
            let mut bulk = Bulk::default();
            let used = |data: &[u8]| bulk.add(data.len(), Instant::now());
            copy(reader, &to_client, used, &on_bulk);
            let _ = to_client.shutdown(Shutdown::Both);
            finished.store(true, Ordering::SeqCst);
        });
    let mut commands = Commands::default();
    copy(&client, writer, |data| commands.read(data), on_use);
    let _ = client.shutdown(Shutdown::Both);
    if down.is_err() {
        return;
    }
    // A cancel lands only on a read already pending: ask again until the guest side has ended.
    for _ in 0..200 {
        closer();
        if done.load(Ordering::SeqCst) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::sync::Mutex;
    use std::sync::mpsc::{self, Receiver, Sender};

    use super::*;

    #[test]
    fn a_taken_port_is_named() {
        let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = other.local_addr().unwrap().port();
        let error = start("nobody", ADB_GUEST_PORT, port, Arc::new(|| {})).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
        let said = error.to_string();
        assert!(said.contains(&format!("ADB port {port} ")) && !said.contains("os error"));
    }

    /// A guest that echoes each line in capitals over an in-memory link.
    struct Upper;

    struct Chunks(Receiver<Vec<u8>>, Vec<u8>);

    impl Read for Chunks {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.1.is_empty() {
                match self.0.recv() {
                    Ok(chunk) if !chunk.is_empty() => self.1 = chunk,
                    _ => return Ok(0),
                }
            }
            let count = buf.len().min(self.1.len());
            buf[..count].copy_from_slice(&self.1[..count]);
            self.1.drain(..count);
            Ok(count)
        }
    }

    struct Sending(Sender<Vec<u8>>);

    impl Write for Sending {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .send(buf.to_vec())
                .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Connector for Upper {
        fn open(&self, _timeout: Duration) -> io::Result<Link> {
            let (to_guest, from_host) = mpsc::channel();
            let (to_host, from_guest) = mpsc::channel();
            let waker = Mutex::new(to_host.clone());
            thread::spawn(move || {
                let mut lines = BufReader::new(Chunks(from_host, Vec::new()));
                let mut line = String::new();
                while lines.read_line(&mut line).unwrap_or(0) > 0 {
                    let _ = to_host.send(line.to_uppercase().into_bytes());
                    line.clear();
                }
                let _ = to_host.send(Vec::new());
            });
            Ok(Link::new(
                Box::new(Chunks(from_guest, Vec::new())),
                Box::new(Sending(to_guest)),
                Box::new(move || {
                    let _ = waker.lock().unwrap().send(Vec::new());
                }),
            ))
        }
    }

    #[test]
    fn clients_reach_the_guest_both_ways() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        serve(listener, Arc::new(Upper), Arc::new(|| {})).unwrap();
        for _ in 0..2 {
            let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            client.write_all(b"host:version\n").unwrap();
            let mut answer = String::new();
            BufReader::new(&client).read_line(&mut answer).unwrap();
            assert_eq!(answer, "HOST:VERSION\n");
        }
    }
}
