// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Devices that go with their client (ADR 0050): a program that starts a device with `stop_with_client` wants Android
//! shut down when the program is gone, also when it was ended without a chance to ask for it. A client is its name:
//! while one connection with that name is there, its devices go on. Known while the service runs: after its restart
//! such a device goes on until somebody stops it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::service::Service;

/// How long a client may be away: its connection may break, and a program that starts again finds its devices running.
const GRACE: Duration = Duration::from_secs(15);
/// Android's own shutdown on a busy computer; after it the virtual machine is ended.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(90);

pub struct WithClient {
    /// Device id → the name of the client it goes with.
    devices: Mutex<HashMap<String, String>>,
    grace: Mutex<Duration>,
}

impl Default for WithClient {
    fn default() -> WithClient {
        WithClient {
            devices: Mutex::default(),
            grace: Mutex::new(GRACE),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl WithClient {
    /// The device was started and goes with `client`; `None`: with nobody.
    pub(crate) fn started(&self, device: &str, client: Option<&str>) {
        match client {
            Some(client) => lock(&self.devices).insert(device.into(), client.into()),
            None => lock(&self.devices).remove(device),
        };
    }

    /// Another time for a client to come back (15 s; shorter in tests).
    pub fn set_grace(&self, grace: Duration) {
        *lock(&self.grace) = grace;
    }

    /// The devices of `client`, which from now on go with nobody.
    fn take(&self, client: &str) -> Vec<String> {
        let mut devices = lock(&self.devices);
        let mut taken = Vec::new();
        devices.retain(|device, with| {
            let goes = with == client;
            if goes {
                taken.push(device.clone());
            }
            !goes
        });
        taken
    }

    fn any(&self, client: &str) -> bool {
        lock(&self.devices).values().any(|with| with == client)
    }
}

/// A connection of `client` ended: when it was the last one and none comes back in time, its devices are shut down.
pub(crate) fn client_gone(service: &Arc<Service>, client: &str) {
    if service.hub.connected_as(client) || !service.with_client.any(client) {
        return;
    }
    let (service, client) = (service.clone(), client.to_string());
    thread::spawn(move || {
        let grace = *lock(&service.with_client.grace);
        thread::sleep(grace);
        if service.hub.connected_as(&client) || service.shutdown_requested() {
            return;
        }
        for device in service.with_client.take(&client) {
            let (service, client) = (service.clone(), client.clone());
            // Each on its own: a device takes seconds to minutes to shut down.
            thread::spawn(move || {
                service.restarts.cancel(&device);
                // A device that has ended meanwhile refuses, and that is all right.
                let _ = service.supervisor.stop(&device, &client, SHUTDOWN_LIMIT);
            });
        }
    });
}
