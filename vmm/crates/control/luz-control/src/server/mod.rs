// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The LVMP server core (`docs/lvmp.md`, ADR 0027): transport-agnostic, lines in and lines out.
//!
//! A [`Server`] holds the method table, the request-id cache and the connected clients. Each client gets a
//! [`Connection`] and an outbox of lines (responses and the events it asked for in `session.hello`); events come
//! from any thread through [`Server::notify`]. [`serve_pipe`] puts the server on a named pipe.

mod connection;
mod methods;
mod pipe;
mod replies;

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

pub use connection::Connection;
pub use luz_platform::lines::{Line, LineReader};
pub use methods::{Handler, MethodResult, MethodTable, encode};
pub use pipe::serve_pipe;
pub use replies::{REPLY_LIMIT, REPLY_TTL};

use crate::protocol::types::common::Arch;
use crate::protocol::{Event, JsonRpcVersion, Notification};
use replies::ReplyCache;

/// LVMP versions the server speaks, newest first; a client gets the highest one it also offers.
pub const VERSIONS: &[&str] = &[
    "1.12", "1.11", "1.10", "1.9", "1.8", "1.7", "1.6", "1.5", "1.4", "1.3", "1.2", "1.1", "1.0",
];

/// Lines waiting for one client; beyond it events for that client are dropped (a client that does not read).
pub const OUTBOX_LINES: usize = 4096;

/// How often [`Server::drain`] looks again.
const DRAIN_STEP: Duration = Duration::from_millis(5);

/// What `session.hello` tells about the server.
#[derive(Debug, Clone)]
pub struct ServerInfo {
    /// Server name and version (`luzvm/0.1.0`).
    pub server: String,
    /// Board description name (`lvb-x86-64-minimal`).
    pub board: String,
    pub arch: Arch,
    /// Events this server can send; a client subscribes to a subset.
    pub events: Vec<String>,
}

impl ServerInfo {
    pub fn new(server: &str, board: &str, arch: Arch, events: &[&str]) -> ServerInfo {
        ServerInfo {
            server: server.into(),
            board: board.into(),
            arch,
            events: events.iter().map(|name| (*name).to_string()).collect(),
        }
    }
}

/// One LVMP server; clones share it.
#[derive(Clone)]
pub struct Server {
    shared: Arc<Shared>,
}

pub(crate) struct Shared {
    pub(crate) info: ServerInfo,
    pub(crate) methods: MethodTable,
    pub(crate) replies: Mutex<ReplyCache>,
    clients: Mutex<Vec<Client>>,
    next_client: AtomicU64,
    dropped_events: AtomicU64,
    /// Calls being answered and lines the transport has not written yet ([`Server::drain`]).
    unsent: AtomicUsize,
}

struct Client {
    id: u64,
    events: HashSet<String>,
    outbox: SyncSender<String>,
}

impl Server {
    pub fn new(info: ServerInfo, methods: MethodTable) -> Server {
        Server::with_replies(info, methods, REPLY_LIMIT, REPLY_TTL)
    }

    /// A server whose request-id cache keeps `limit` ids for `ttl` (tests).
    pub fn with_replies(
        info: ServerInfo,
        methods: MethodTable,
        limit: usize,
        ttl: Duration,
    ) -> Server {
        Server {
            shared: Arc::new(Shared {
                info,
                methods,
                replies: Mutex::new(ReplyCache::new(limit, ttl)),
                clients: Mutex::new(Vec::new()),
                next_client: AtomicU64::new(1),
                dropped_events: AtomicU64::new(0),
                unsent: AtomicUsize::new(0),
            }),
        }
    }

    /// A new client: its connection and the lines to send it, each ending with `\n`.
    pub fn connect(&self) -> (Connection, Receiver<String>) {
        let (outbox, lines) = mpsc::sync_channel(OUTBOX_LINES);
        let id = self.shared.next_client.fetch_add(1, Ordering::Relaxed);
        lock(&self.shared.clients).push(Client {
            id,
            events: HashSet::new(),
            outbox: outbox.clone(),
        });
        (Connection::new(self.shared.clone(), id, outbox), lines)
    }

    /// Sends `event` to every client that asked for it; returns how many got it.
    pub fn notify(&self, event: Event) -> usize {
        let name = event.name();
        let notification = Notification {
            jsonrpc: JsonRpcVersion::Spec20,
            event,
        };
        let Ok(mut line) = serde_json::to_string(&notification) else {
            return 0;
        };
        line.push('\n');
        let clients = lock(&self.shared.clients);
        let mut delivered = 0;
        for client in clients.iter().filter(|client| client.events.contains(name)) {
            self.shared.owe();
            match client.outbox.try_send(line.clone()) {
                Ok(()) => {
                    delivered += 1;
                    continue;
                }
                Err(TrySendError::Full(_)) => {
                    self.shared.dropped_events.fetch_add(1, Ordering::Relaxed);
                }
                Err(TrySendError::Disconnected(_)) => {}
            }
            self.shared.settle();
        }
        delivered
    }

    /// Waits up to `timeout` until the calls in progress are answered and every line is written: the last events
    /// and replies before the process ends. `false` when something is left.
    pub fn drain(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while self.shared.unsent.load(Ordering::Acquire) > 0 {
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(DRAIN_STEP);
        }
        true
    }

    /// The transport wrote a line of [`Server::connect`]'s receiver, or gave it up with its client.
    pub(crate) fn written(&self) {
        self.shared.settle();
    }

    /// Connected clients.
    pub fn clients(&self) -> usize {
        lock(&self.shared.clients).len()
    }

    /// Events dropped because a client's outbox was full.
    pub fn dropped_events(&self) -> u64 {
        self.shared.dropped_events.load(Ordering::Relaxed)
    }
}

impl Shared {
    /// One more call to answer or line to write.
    pub(crate) fn owe(&self) {
        self.unsent.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn settle(&self) {
        self.unsent.fetch_sub(1, Ordering::AcqRel);
    }

    pub(crate) fn subscribe(&self, client: u64, events: HashSet<String>) {
        if let Some(entry) = lock(&self.clients).iter_mut().find(|c| c.id == client) {
            entry.events = events;
        }
    }

    pub(crate) fn remove(&self, client: u64) {
        lock(&self.clients).retain(|entry| entry.id != client);
    }
}

/// Locks `mutex`, going on after a panic of another holder (the data stays consistent: no holder leaves it half
/// written).
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
