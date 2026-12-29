// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The connected clients and what each listens to; every event of the service goes out through here.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use luz_api::protocol::{Event, JsonRpcVersion, Notification};
use luz_api::types::device::DeviceEvent;
use luz_api::types::devices::{DeviceBootProgress, DeviceGraphics, DeviceHealth, StateChange};
use luz_runner::supervisor::Reporter;
use serde_json::Value;

use crate::compat;
use crate::outbox::Outbox;
use crate::remote::Remote;

/// One connection: its name after `session.hello`, its subscriptions and its outgoing lines.
struct Client {
    name: Option<String>,
    /// Minor of the session's version: older sessions get events without later members (`compat`).
    minor: u32,
    events: HashSet<String>,
    /// Device id → the LVMP events of that device this connection receives.
    devices: HashMap<String, HashSet<String>>,
    out: Outbox,
    /// A client over the network that does not get everything as it is (ADR 0044).
    limited: Option<Remote>,
}

#[derive(Default)]
pub struct Hub {
    clients: Mutex<HashMap<u64, Client>>,
    next: AtomicU64,
}

impl Hub {
    /// A new connection that writes through `out`; returns its id.
    pub(crate) fn register(&self, out: Outbox, remote: Option<&Remote>) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let client = Client {
            name: None,
            minor: 0,
            events: HashSet::new(),
            devices: HashMap::new(),
            out,
            limited: remote.filter(|remote| !remote.manages()).cloned(),
        };
        if let Ok(mut clients) = self.clients.lock() {
            clients.insert(id, client);
        }
        id
    }

    pub fn unregister(&self, id: u64) {
        if let Ok(mut clients) = self.clients.lock() {
            clients.remove(&id);
        }
    }

    /// Whether the connection `id` is still there.
    pub fn connected(&self, id: u64) -> bool {
        self.clients
            .lock()
            .is_ok_and(|clients| clients.contains_key(&id))
    }

    /// Whether a connection of a client called `name` is there.
    pub(crate) fn connected_as(&self, name: &str) -> bool {
        self.clients.lock().is_ok_and(|clients| {
            clients
                .values()
                .any(|client| client.name.as_deref() == Some(name))
        })
    }

    /// Records the client's name, its version's minor and the events it listed in `session.hello`.
    pub fn hello(&self, id: u64, name: &str, minor: u32, events: &[String]) {
        if let Some(client) = self
            .clients
            .lock()
            .ok()
            .as_mut()
            .and_then(|c| c.get_mut(&id))
        {
            client.name = Some(name.into());
            client.minor = minor;
            client.events = events.iter().cloned().collect();
        }
    }

    /// Replaces the LVMP events of `device` the connection receives; empty ends the subscription.
    pub fn subscribe(&self, id: u64, device: &str, events: &[String]) {
        if let Some(client) = self
            .clients
            .lock()
            .ok()
            .as_mut()
            .and_then(|c| c.get_mut(&id))
        {
            if events.is_empty() {
                client.devices.remove(device);
            } else {
                client
                    .devices
                    .insert(device.into(), events.iter().cloned().collect());
            }
        }
    }

    /// Connections that finished `session.hello`.
    pub fn count(&self) -> usize {
        self.clients
            .lock()
            .map(|c| c.values().filter(|client| client.name.is_some()).count())
            .unwrap_or(0)
    }

    /// Sends `event` to every connection that listed it.
    pub fn broadcast(&self, event: Event) {
        let name = event.name();
        let line = line(event);
        if let Ok(clients) = self.clients.lock() {
            for client in clients
                .values()
                .filter(|client| client.events.contains(name))
            {
                let text = if compat::current(client.minor) && client.limited.is_none() {
                    Some(line.clone())
                } else {
                    seen(&line, name, client)
                };
                if let Some(text) = text {
                    client.out.line(text);
                }
            }
        }
    }

    /// Forgets the subscriptions to a deleted device.
    pub fn device_removed(&self, device: &str) {
        if let Ok(mut clients) = self.clients.lock() {
            for client in clients.values_mut() {
                client.devices.remove(device);
            }
        }
    }
}

/// `line` without the members the client's session does not know and what its token does not show; `None`: the event is
/// not for it.
fn seen(line: &str, name: &str, client: &Client) -> Option<String> {
    let mut notification = serde_json::from_str::<Value>(line).ok()?;
    let payload = &mut notification["params"];
    if let Some(remote) = &client.limited
        && !remote.event(name, payload)
    {
        return None;
    }
    if compat::unknown(name, client.minor, payload) {
        return None;
    }
    compat::event(name, client.minor, payload);
    let mut text = notification.to_string();
    text.push('\n');
    Some(text)
}

fn line(event: Event) -> String {
    let notification = Notification {
        jsonrpc: JsonRpcVersion::Spec20,
        event,
    };
    let mut text = serde_json::to_string(&notification).unwrap_or_default();
    text.push('\n');
    text
}

impl Reporter for Hub {
    fn state(&self, change: StateChange) {
        self.broadcast(Event::DeviceState(change));
    }

    fn progress(&self, progress: DeviceBootProgress) {
        self.broadcast(Event::DeviceBootProgress(progress));
    }

    fn health(&self, health: DeviceHealth) {
        self.broadcast(Event::DeviceHealth(health));
    }

    fn graphics(&self, graphics: DeviceGraphics) {
        self.broadcast(Event::DeviceGraphics(graphics));
    }

    fn lvmp_event(&self, device: &str, event: &str, params: &Value) {
        let Ok(clients) = self.clients.lock() else {
            return;
        };
        let wanted = |client: &&Client| {
            client
                .devices
                .get(device)
                .is_some_and(|set| set.contains(event))
        };
        let mut text = None;
        for client in clients.values().filter(wanted) {
            let text = text.get_or_insert_with(|| {
                line(Event::DeviceEvent(DeviceEvent {
                    device: device.into(),
                    event: event.into(),
                    params: params.clone(),
                }))
            });
            let text = match &client.limited {
                None => Some(text.clone()),
                Some(_) => seen(text, "device.event", client),
            };
            if let Some(text) = text {
                client.out.line(text);
            }
        }
    }
}
