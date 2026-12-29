// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service API over the network (ADR 0031, `docs/api.md`, "Network access"): a WebSocket that is off until the user
//! switches it on, always asks for a token and uses TLS on every address but loopback.

mod connection;
mod limits;
mod listener;
mod request;
mod settings;
#[cfg_attr(not(windows), path = "tls_none.rs")]
mod tls;
pub(crate) mod tokens;
mod transport;
mod writer;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use luz_api::protocol::ErrorKind;
use luz_api::types::access::{ComputerAddress, NetworkAccess, NetworkChoice};
use luz_platform::addresses;

use self::limits::{Delays, Gate};
use self::listener::Listener;
use self::request::Rules;
use crate::service::{Failure, Service, fail};

/// Writes one line into the service's log.
pub type Log = fn(&str);

/// Whether and how the service listens now (`access.list`).
#[derive(Default)]
pub struct Network {
    state: Mutex<NetworkAccess>,
    /// Held while it changes.
    listener: Mutex<Option<Listener>>,
    log: Mutex<Option<Log>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Network {
    pub fn state(&self) -> NetworkAccess {
        NetworkAccess {
            computer_addresses: computer_addresses(),
            ..lock(&self.state).clone()
        }
    }

    /// While it listens the service does not end by itself: nobody over the network could start it again.
    pub fn listening(&self) -> bool {
        lock(&self.state).listening.is_some()
    }

    /// The hosts a token below `manage` may send a screen to (`network.stream_hosts`).
    pub(crate) fn stream_hosts(&self) -> Vec<String> {
        lock(&self.state).stream_hosts.clone()
    }

    fn log(&self, line: &str) {
        if let Some(log) = *lock(&self.log) {
            log(line);
        }
    }

    /// Keeps `listener`; `None`: off.
    fn keep(&self, slot: &mut Option<Listener>, listener: Option<Listener>) {
        let state = listener.as_ref().map(|listener| listener.state.clone());
        match state.as_ref().and_then(|state| state.listening.as_deref()) {
            Some(address) => {
                let tls = state.as_ref().is_some_and(|state| state.tls);
                let tls = if tls { "with" } else { "without" };
                self.log(&format!("network: listening on {address} {tls} TLS"));
            }
            None => self.log("network: off"),
        }
        *lock(&self.state) = state.unwrap_or_default();
        *slot = listener;
    }

    fn off(&self, problem: String) {
        self.log(&format!("network: off: {problem}"));
        *lock(&self.state) = NetworkAccess {
            problem: Some(problem),
            ..NetworkAccess::default()
        };
    }
}

/// What every connection needs.
struct Server {
    service: Arc<Service>,
    rules: Rules,
    tls: Option<tls::Config>,
    gate: Arc<Gate>,
    delays: Delays,
    log: Log,
}

/// Listens where `settings.json` or `listen` (`luzd --listen`) says. Without either nothing is opened. Whatever is
/// wrong keeps the network off; the reason goes into the log and into `access.list`.
pub fn start(service: &Arc<Service>, listen: Option<&str>, log: Log) {
    let network = &service.network;
    *lock(&network.log) = Some(log);
    let mut slot = lock(&network.listener);
    let opened = settings::load(&service.dirs.config, listen)
        .and_then(|wanted| wanted.map(|w| Listener::open(service, w, log)).transpose());
    match opened {
        Ok(Some(listener)) => network.keep(&mut slot, Some(listener)),
        Ok(None) => {}
        Err(problem) => network.off(problem),
    }
}

/// `access.set_network`: listens where `choice` says from now on and keeps it in `settings.json`. All connections
/// end, their clients come back by themselves. When it cannot, what was there before stays.
pub(crate) fn change(
    service: &Arc<Service>,
    choice: &NetworkChoice,
) -> Result<NetworkAccess, Failure> {
    let wanted = settings::check(choice.clone())
        .map_err(|problem| fail(ErrorKind::InvalidParams, problem))?;
    let network = &service.network;
    let log = lock(&network.log).unwrap_or(|_| {});
    let mut slot = lock(&network.listener);
    let before = slot.take().map(Listener::close);
    let opened = wanted
        .map(|wanted| Listener::reopen(service, wanted, log))
        .transpose();
    let kept = opened.and_then(
        |listener| match settings::save(&service.dirs.config, choice) {
            Ok(()) => Ok(listener),
            Err(problem) => {
                listener.map(Listener::close);
                Err(problem)
            }
        },
    );
    match kept {
        Ok(listener) => network.keep(&mut slot, listener),
        Err(problem) => {
            if let Some(before) = before {
                match Listener::reopen(service, before, log) {
                    Ok(listener) => network.keep(&mut slot, Some(listener)),
                    Err(problem) => network.off(problem),
                }
            }
            return Err(fail(ErrorKind::Resource, problem));
        }
    }
    Ok(network.state())
}

/// None when the system does not tell: the network can still be switched on with an address the user knows.
fn computer_addresses() -> Vec<ComputerAddress> {
    let of = |own: addresses::Own| ComputerAddress {
        address: own.address.to_string(),
        connection: Some(own.connection).filter(|name| !name.is_empty()),
    };
    let own = addresses::own().unwrap_or_default();
    own.into_iter().map(of).collect()
}
