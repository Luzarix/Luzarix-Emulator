// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The list of proxies and what goes on with it (ADR 0049): the checks that run, the proxies whose exit address is being
//! changed, and the moment in which a changed proxy goes to the running devices.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use luz_api::protocol::ErrorKind;
use luz_library::proxies::Proxies;

use crate::service::{Failure, fail};

/// Checks at once; the others wait for their turn.
const CHECKS: usize = 8;
/// How often a waiting check looks whether anybody still waits for it.
const LOOK_EVERY: Duration = Duration::from_millis(500);

pub(crate) struct ProxyDesk {
    pub(crate) list: Proxies,
    applying: Mutex<()>,
    checks: Mutex<usize>,
    /// A check ended.
    ended: Condvar,
    rotating: Mutex<HashSet<String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ProxyDesk {
    pub(crate) fn load(folder: PathBuf) -> ProxyDesk {
        ProxyDesk {
            list: Proxies::load(folder),
            applying: Mutex::default(),
            checks: Mutex::default(),
            ended: Condvar::new(),
            rotating: Mutex::default(),
        }
    }

    /// Held while a device starts with a proxy of the list, and while a change of the list reaches the running devices:
    /// no device starts with the address from before the change.
    pub(crate) fn applying(&self) -> MutexGuard<'_, ()> {
        lock(&self.applying)
    }

    /// Waits for a turn to check; `None` when `wanted` says that nobody waits for the answer any more.
    pub(crate) fn turn(&self, wanted: impl Fn() -> bool) -> Option<Turn<'_>> {
        let mut running = lock(&self.checks);
        while *running >= CHECKS {
            if !wanted() {
                return None;
            }
            let waited = self.ended.wait_timeout(running, LOOK_EVERY);
            running = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        *running += 1;
        Some(Turn(self))
    }

    /// The change of the exit address of the proxy `id`; `busy` while another one of it runs.
    pub(crate) fn rotate(&self, id: &str) -> Result<Rotation<'_>, Failure> {
        if !lock(&self.rotating).insert(id.into()) {
            let message = "the exit address of the proxy is being changed already";
            return Err(fail(ErrorKind::Busy, message));
        }
        Ok(Rotation {
            desk: self,
            id: id.into(),
        })
    }
}

/// One of the checks at once; given back when dropped.
pub(crate) struct Turn<'a>(&'a ProxyDesk);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *lock(&self.0.checks) -= 1;
        self.0.ended.notify_one();
    }
}

pub(crate) struct Rotation<'a> {
    desk: &'a ProxyDesk,
    id: String,
}

impl Drop for Rotation<'_> {
    fn drop(&mut self) {
        lock(&self.desk.rotating).remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_checks_at_once_and_one_rotation_of_a_proxy() {
        let desk = ProxyDesk::load("nowhere".into());
        let mut turns: Vec<_> = (0..CHECKS).filter_map(|_| desk.turn(|| true)).collect();
        assert_eq!(turns.len(), CHECKS);
        assert!(desk.turn(|| false).is_none(), "nobody waits for it");
        turns.pop();
        assert!(desk.turn(|| false).is_some());
        let first = desk.rotate("a").ok().unwrap();
        assert!(desk.rotate("a").is_err() && desk.rotate("b").is_ok());
        drop(first);
        assert!(desk.rotate("a").is_ok());
    }
}
