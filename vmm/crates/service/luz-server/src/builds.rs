// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The running `layers.build` calls (ADR 0033) with their cancel flags, by the path of the recipe.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::protocol::ErrorKind;

use crate::service::{Failure, fail};

struct Entry {
    /// The connection that asked for it.
    client: u64,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Builds {
    running: Mutex<HashMap<String, Entry>>,
}

impl Builds {
    fn running(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers the build of the recipe at `path`; `busy` while another one of it runs.
    pub(crate) fn start(&self, path: &str, client: u64) -> Result<Building<'_>, Failure> {
        let mut running = self.running();
        if running.contains_key(path) {
            return Err(
                fail(ErrorKind::Busy, "a layer of this recipe is being built").with_detail(path),
            );
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let entry = Entry {
            client,
            cancel: cancel.clone(),
        };
        running.insert(path.to_string(), entry);
        Ok(Building {
            builds: self,
            path: path.to_string(),
            cancel,
        })
    }

    pub fn any(&self) -> bool {
        !self.running().is_empty()
    }

    /// Asks the build of the recipe at `path` to stop; `not_found` when none runs.
    pub(crate) fn cancel(&self, path: &str) -> Result<(), Failure> {
        let running = self.running();
        let entry = running.get(path).ok_or_else(|| {
            fail(
                ErrorKind::NotFound,
                "no layer of this recipe is being built",
            )
            .with_detail(path)
        })?;
        entry.cancel.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// The connection `client` ended: nobody waits for its builds.
    pub(crate) fn client_gone(&self, client: u64) {
        self.cancel_where(|entry| entry.client == client);
    }

    /// The service ends: stops every build and waits up to `timeout` until their folders are gone.
    pub(crate) fn end(&self, timeout: Duration) {
        self.cancel_where(|_| true);
        let deadline = Instant::now() + timeout;
        while self.any() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn cancel_where(&self, chosen: impl Fn(&Entry) -> bool) {
        for entry in self.running().values().filter(|entry| chosen(entry)) {
            entry.cancel.store(true, Ordering::SeqCst);
        }
    }
}

/// A running build; dropping it ends the registration.
pub(crate) struct Building<'a> {
    builds: &'a Builds,
    path: String,
    cancel: Arc<AtomicBool>,
}

impl Building<'_> {
    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

impl Drop for Building<'_> {
    fn drop(&mut self) {
        self.builds.running().remove(&self.path);
    }
}
