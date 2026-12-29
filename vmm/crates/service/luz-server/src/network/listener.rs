// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The open port of the API (ADR 0031): from opening it to ending every connection that came through it.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use luz_api::types::access::NetworkAccess;

use super::limits::{Delays, Gate};
use super::request::Rules;
use super::settings::Wanted;
use super::{Log, Server, connection, tls, tokens};
use crate::service::Service;

const ACCEPT_AGAIN: Duration = Duration::from_millis(200);
/// How long a port that was in use a moment ago may take to be free: its last connections are just ending.
const FREE_WITHIN: Duration = Duration::from_secs(2);
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// What listens now.
pub(super) struct Listener {
    pub(super) state: NetworkAccess,
    wanted: Wanted,
    address: SocketAddr,
    gate: Arc<Gate>,
    thread: JoinHandle<()>,
}

impl Listener {
    /// Opens the port `wanted` names; the reason, for people, when it cannot.
    pub(super) fn open(service: &Arc<Service>, wanted: Wanted, log: Log) -> Result<Self, String> {
        service.tokens.check()?;
        let own = service.dirs.data.join(tokens::FOLDER);
        let tls = wanted
            .tls
            .then(|| tls::Config::load(wanted.named.as_ref(), &own, &wanted.listen, &wanted.hosts))
            .transpose()?;
        let cannot = |error: std::io::Error| format!("cannot listen on {}: {error}", wanted.listen);
        let listener = TcpListener::bind(wanted.listen).map_err(cannot)?;
        let address = listener.local_addr().map_err(cannot)?;
        let state = NetworkAccess {
            listening: Some(address.to_string()),
            tls: tls.is_some(),
            certificate_sha256: tls.as_ref().map(|tls| tls.fingerprint.clone()),
            certificate_file: tls.as_ref().and_then(|tls| tls.own_file.clone()),
            origins: wanted.origins.clone(),
            hosts: wanted.hosts.clone(),
            stream_hosts: wanted.stream_hosts.clone(),
            ..NetworkAccess::default()
        };
        let gate = Arc::new(Gate::default());
        let server = Arc::new(Server {
            service: service.clone(),
            rules: Rules {
                loopback: address.ip().is_loopback(),
                origins: wanted.origins.clone(),
                hosts: wanted.hosts.clone(),
            },
            tls,
            gate: gate.clone(),
            delays: Delays::default(),
            log,
        });
        let thread = thread::Builder::new()
            .name("network-accept".into())
            .spawn(move || accept(&server, &listener))
            .map_err(|error| format!("no thread for the network: {error}"))?;
        Ok(Listener {
            state,
            wanted,
            address,
            gate,
            thread,
        })
    }

    /// [`Listener::open`] right after another listener was closed, which may have had the same port.
    pub(super) fn reopen(service: &Arc<Service>, wanted: Wanted, log: Log) -> Result<Self, String> {
        let until = Instant::now() + FREE_WITHIN;
        loop {
            match Listener::open(service, wanted.clone(), log) {
                Err(_) if port_taken(&wanted) && Instant::now() < until => {
                    thread::sleep(LOOK_AGAIN);
                }
                opened => return opened,
            }
        }
    }

    /// Ends every connection and frees the port; what it was opened with.
    pub(super) fn close(self) -> Wanted {
        self.gate.close();
        // The thread waits for a connection: this one makes it look. An address this computer no longer has cannot be
        // reached; the thread then ends with the service, and nobody can come through it.
        let _ = TcpStream::connect_timeout(&reachable(self.address), Duration::from_secs(1));
        let until = Instant::now() + FREE_WITHIN;
        while !self.thread.is_finished() && Instant::now() < until {
            thread::sleep(LOOK_AGAIN);
        }
        self.wanted
    }
}

fn port_taken(wanted: &Wanted) -> bool {
    TcpListener::bind(wanted.listen)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::AddrInUse)
}

/// `address`, or loopback for one that means every address of this computer.
fn reachable(address: SocketAddr) -> SocketAddr {
    let mut address = address;
    if address.ip().is_unspecified() {
        address.set_ip(match address {
            SocketAddr::V4(_) => Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => Ipv6Addr::LOCALHOST.into(),
        });
    }
    address
}

/// Until the gate is closed.
fn accept(server: &Arc<Server>, listener: &TcpListener) {
    loop {
        let accepted = listener.accept();
        if server.gate.closed() {
            return;
        }
        let Ok((socket, from)) = accepted else {
            // Out of handles, or a client that was gone before it was accepted.
            thread::sleep(ACCEPT_AGAIN);
            continue;
        };
        let address = from.ip().to_canonical();
        // Over a limit: the connection is closed without a word.
        let Some(place) = server.gate.admit(address) else {
            continue;
        };
        let server = server.clone();
        // Without a thread the closure is dropped, and the connection with it.
        let _ = thread::Builder::new()
            .name("network-client".into())
            .spawn(move || connection::serve(&server, place, socket, address));
    }
}
