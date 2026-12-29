// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the service keeps of the images it prepares (ADR 0029): the running preparations with their cancel flags, one
//! per image, and the supervisor of their hidden devices.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::thread;
use std::time::{Duration, Instant};

use luz_api::protocol::ErrorKind;
use luz_api::types::devices::{DeviceBootProgress, DeviceGraphics, DeviceHealth, StateChange};
use luz_library::rules::free_adb_port;
use luz_library::{images, prepared};
use luz_runner::end_left_over;
use luz_runner::runtime::Runtime;
use luz_runner::supervisor::{Reporter, Supervisor};
use serde_json::Value;

use crate::service::{Failure, Service, fail};

/// Nobody hears of a hidden device: no client may take it for one of the user's.
struct Silent;

impl Reporter for Silent {
    fn state(&self, _: StateChange) {}
    fn progress(&self, _: DeviceBootProgress) {}
    fn health(&self, _: DeviceHealth) {}
    fn graphics(&self, _: DeviceGraphics) {}
    fn lvmp_event(&self, _: &str, _: &str, _: &Value) {}
}

struct Entry {
    /// The connection that asked for it.
    client: u64,
    cancel: Arc<AtomicBool>,
    adb_port: u16,
}

/// The service's preparations.
pub struct Prepares {
    /// Runs the hidden devices apart from the user's: they are in no list, count or event.
    pub(crate) supervisor: Arc<Supervisor>,
    /// Image id → its running preparation.
    running: Mutex<HashMap<String, Entry>>,
    /// Read while a device is made from a prepared disk, written while one is replaced or deleted.
    disks: RwLock<()>,
}

impl Prepares {
    pub(crate) fn new(runtime: Arc<dyn Runtime>) -> Prepares {
        Prepares {
            supervisor: Supervisor::new(runtime, Arc::new(Silent)),
            running: Mutex::default(),
            disks: RwLock::default(),
        }
    }

    fn running(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The prepared disks stay as they are while this is held.
    pub(crate) fn reading(&self) -> RwLockReadGuard<'_, ()> {
        self.disks.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Nobody copies a prepared disk while this is held.
    pub(crate) fn writing(&self) -> RwLockWriteGuard<'_, ()> {
        self.disks.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers the preparation of `image` for the connection `client`; `busy` while another one runs. Its hidden
    /// device gets an ADB port apart from the ports `held` by the user's devices.
    pub(crate) fn start(
        &self,
        image: &str,
        client: u64,
        mut held: Vec<u16>,
    ) -> Result<Running<'_>, Failure> {
        let mut running = self.running();
        if running.contains_key(image) {
            return Err(busy(image));
        }
        held.extend(running.values().map(|entry| entry.adb_port));
        let adb_port = free_adb_port(&held)
            .ok_or_else(|| fail(ErrorKind::Resource, "no free ADB port in 7100–7299"))?;
        let cancel = Arc::new(AtomicBool::new(false));
        let entry = Entry {
            client,
            cancel: cancel.clone(),
            adb_port,
        };
        running.insert(image.to_string(), entry);
        Ok(Running {
            prepares: self,
            image: image.to_string(),
            cancel,
            adb_port,
        })
    }

    /// Fails with `busy` while `image` is being prepared.
    pub(crate) fn check_free(&self, image: &str) -> Result<(), Failure> {
        if self.running().contains_key(image) {
            return Err(busy(image));
        }
        Ok(())
    }

    /// ADB ports of the hidden devices.
    pub(crate) fn adb_ports(&self) -> Vec<u16> {
        self.running().values().map(|e| e.adb_port).collect()
    }

    /// Whether an image is being prepared.
    pub fn any(&self) -> bool {
        !self.running().is_empty()
    }

    /// Asks the running preparation of `image` to stop; `not_found` when none runs.
    pub(crate) fn cancel(&self, image: &str) -> Result<(), Failure> {
        match self.running().get(image) {
            Some(entry) => {
                entry.cancel.store(true, Ordering::SeqCst);
                Ok(())
            }
            None => {
                Err(fail(ErrorKind::NotFound, "the image is not being prepared").with_detail(image))
            }
        }
    }

    /// The connection `client` ended: nobody waits for its preparations.
    pub(crate) fn client_gone(&self, client: u64) {
        self.cancel_where(|entry| entry.client == client);
    }

    /// The service ends: stops every preparation and waits up to `timeout` until their devices are gone.
    pub(crate) fn end(&self, timeout: Duration) {
        self.cancel_where(|_| true);
        let deadline = Instant::now() + timeout;
        while self.any() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn cancel_where(&self, chosen: impl Fn(&Entry) -> bool) {
        for entry in self.running().values().filter(|entry| chosen(entry)) {
            entry.cancel.store(true, Ordering::SeqCst);
        }
    }
}

fn busy(image: &str) -> Failure {
    fail(ErrorKind::Busy, "the image is being prepared").with_detail(image)
}

/// A running preparation of one image; dropping it ends the registration.
pub(crate) struct Running<'a> {
    prepares: &'a Prepares,
    image: String,
    cancel: Arc<AtomicBool>,
    pub adb_port: u16,
}

impl Running<'_> {
    /// Fails with `cancelled` once somebody asked it to stop.
    pub(crate) fn check(&self) -> Result<(), Failure> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(fail(ErrorKind::Cancelled, "the preparation was cancelled"));
        }
        Ok(())
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.prepares.running().remove(&self.image);
    }
}

/// Clears away, in the background, what an earlier service left: its hidden devices with their folders, copies that
/// were never finished, and prepared disks of images that are gone.
pub(crate) fn clean(service: &Arc<Service>) {
    let dir = service.dirs.prepared();
    if !dir.is_dir() {
        return;
    }
    let left = prepared::left_over(&dir);
    let service = service.clone();
    thread::spawn(move || {
        for (folder, device) in left {
            end_left_over(service.supervisor.runtime().as_ref(), &device);
            let _ = prepared::remove_work(&folder);
        }
        // Without the images folder (a drive that is not there) nothing tells which images are gone.
        let images_dir = &service.settings.images_dir;
        if images_dir.is_dir() {
            let _writing = service.prepares.writing();
            prepared::remove_unused(&dir, &images::scan(images_dir));
        }
    });
}
