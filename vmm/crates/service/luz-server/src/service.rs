// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service's state: the device records, the supervisor of running devices and the clients' hub.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use luz_api::protocol::{ErrorKind, ErrorObject};
use luz_api::types::devices::{DeviceInfo, StopCause};
use luz_api::types::host::HostCheck;
use luz_library::ids::{is_device_id, now_ms};
use luz_library::paths::DataDirs;
use luz_library::records::{self, DeviceRecord};
use luz_library::rules::same_name;
use luz_library::settings::Settings;
use luz_runner::runtime::Runtime;
use luz_runner::supervisor::Supervisor;

use crate::builds::Builds;
use crate::cache::RequestCache;
use crate::holds::Holds;
use crate::hub::Hub;
use crate::imports::Imports;
use crate::network::Network;
use crate::network::tokens::Tokens;
use crate::prepares::{self, Prepares};
use crate::proxies::ProxyDesk;
use crate::pulls::Pulls;
use crate::restart::{self, Restarts};
use crate::starters::Starters;
use crate::streams::Streams;
use crate::with_client::WithClient;

/// The answer of a failed method.
pub type Failure = ErrorObject;

pub fn fail(kind: ErrorKind, message: impl Into<String>) -> Failure {
    ErrorObject::new(kind, message)
}

pub struct Service {
    pub dirs: DataDirs,
    pub settings: Settings,
    pub hub: Arc<Hub>,
    pub supervisor: Arc<Supervisor>,
    records: Mutex<Vec<DeviceRecord>>,
    pub started_at_ms: u64,
    pub cache: RequestCache,
    /// The last `host.check` result (ADR 0018).
    pub host_check: Mutex<Option<HostCheck>>,
    /// Restarts after a lost GPU (ADR 0021).
    pub restarts: Restarts,
    /// Screen streams (ADR 0023).
    pub streams: Streams,
    /// Downloads of runtime packs and images (ADR 0028).
    pub pulls: Pulls,
    /// Preparations of images (ADR 0029).
    pub prepares: Prepares,
    /// Builds of layers from recipes (ADR 0033).
    pub builds: Builds,
    /// Imports of a user's own images (ADR 0013, ADR 0047).
    pub imports: Imports,
    /// The proxies devices can use (ADR 0049).
    pub(crate) proxies: ProxyDesk,
    /// Whether the API is open to the network, and the tokens of its clients (ADR 0031).
    pub network: Network,
    pub tokens: Arc<Tokens>,
    /// Which token started a device (ADR 0044).
    pub(crate) starters: Starters,
    /// Devices that go with the client that started them (ADR 0050).
    pub with_client: WithClient,
    /// Devices whose files a call works on (ADR 0040).
    pub(crate) holds: Holds,
    /// Held while a new device gets its name and its ADB port.
    pub(crate) adding: Mutex<()>,
    shutdown: AtomicBool,
}

impl Service {
    /// Loads the records and takes over devices whose runtime still runs.
    pub fn new(dirs: DataDirs, settings: Settings, runtime: Arc<dyn Runtime>) -> Arc<Service> {
        let hub = Arc::new(Hub::default());
        let prepares = Prepares::new(runtime.clone());
        let supervisor = Supervisor::new(runtime, hub.clone());
        let loaded = records::load_all(&dirs);
        for record in &loaded {
            supervisor.adopt(&record.id, &dirs.device(&record.id));
        }
        let tokens = Tokens::load(&dirs.data);
        let proxies = ProxyDesk::load(dirs.proxies());
        let service = Arc::new(Service {
            dirs,
            settings,
            hub,
            supervisor,
            records: Mutex::new(loaded),
            started_at_ms: now_ms(),
            cache: RequestCache::default(),
            host_check: Mutex::new(None),
            restarts: Restarts::default(),
            streams: Streams::default(),
            pulls: Pulls::default(),
            prepares,
            builds: Builds::default(),
            imports: Imports::default(),
            proxies,
            network: Network::default(),
            tokens,
            starters: Starters::default(),
            with_client: WithClient::default(),
            holds: Holds::default(),
            adding: Mutex::default(),
            shutdown: AtomicBool::new(false),
        });
        prepares::clean(&service);
        let weak = Arc::downgrade(&service);
        service.supervisor.set_end_handler(Arc::new(
            move |id: &str, cause: StopCause, booted: bool, started_by: &str| {
                if let Some(service) = weak.upgrade() {
                    restart::after_end(&service, id, cause, booted, started_by);
                }
            },
        ));
        let weak = Arc::downgrade(&service);
        service
            .supervisor
            .set_frozen_handler(Arc::new(move |id: &str| {
                if let Some(service) = weak.upgrade() {
                    restart::when_frozen(&service, id);
                }
            }));
        service
    }

    /// Every record, oldest first.
    pub fn records(&self) -> Vec<DeviceRecord> {
        self.records.lock().map(|r| r.clone()).unwrap_or_default()
    }

    /// The record a selector names: an id first, then a name ignoring case.
    pub fn resolve(&self, selector: &str) -> Result<DeviceRecord, Failure> {
        find(self.records(), selector)
    }

    /// The device as clients see it.
    pub fn info(&self, record: &DeviceRecord) -> DeviceInfo {
        let live = self.supervisor.live(&record.id);
        let mut info = record.info(&live);
        info.suspended = live.is_stopped() && self.is_suspended(&record.id);
        info
    }

    /// Whether the next start of the device goes on from a saved state (ADR 0040).
    pub fn is_suspended(&self, id: &str) -> bool {
        luz_snapshot::suspended(&self.dirs.device(id)).is_some()
    }

    /// Writes `record` and keeps it (a new one is added).
    pub fn put(&self, record: DeviceRecord) -> Result<(), Failure> {
        records::save(&self.dirs, &record).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        if let Ok(mut all) = self.records.lock() {
            match all.iter_mut().find(|r| r.id == record.id) {
                Some(slot) => *slot = record,
                None => all.push(record),
            }
        }
        Ok(())
    }

    /// Deletes the device's record and folder.
    pub fn remove(&self, id: &str) -> Result<(), Failure> {
        records::remove(&self.dirs, id).map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        if let Ok(mut all) = self.records.lock() {
            all.retain(|r| r.id != id);
        }
        self.hub.device_removed(id);
        self.starters.started(id, None);
        Ok(())
    }

    /// Whether another device already has the name.
    pub fn name_taken(&self, name: &str, except: Option<&str>) -> bool {
        self.records()
            .iter()
            .any(|r| same_name(&r.name, name) && Some(r.id.as_str()) != except)
    }

    /// Fails with `force_required` when `client` did not create the device and did not pass `force`.
    pub fn check_owner(
        &self,
        record: &DeviceRecord,
        client: &str,
        force: bool,
    ) -> Result<(), Failure> {
        if force || record.creator == client {
            return Ok(());
        }
        Err(fail(
            ErrorKind::ForceRequired,
            "the device was created by another client",
        )
        .with_detail(&record.creator))
    }

    /// Nothing runs, nobody is connected and nobody could come over the network: the service may exit.
    pub fn quiet(&self) -> bool {
        self.hub.count() == 0
            && self.supervisor.running().is_empty()
            && !self.prepares.any()
            && !self.builds.any()
            && !self.network.listening()
    }

    pub fn request_shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }

    pub fn shutdown_requested(&self) -> bool {
        self.shutdown.load(Ordering::SeqCst)
    }
}

/// The record of `records` a selector names.
pub(crate) fn find(records: Vec<DeviceRecord>, selector: &str) -> Result<DeviceRecord, Failure> {
    let by_id = is_device_id(selector)
        .then(|| records.iter().position(|r| r.id == selector))
        .flatten();
    by_id
        .or_else(|| records.iter().position(|r| same_name(&r.name, selector)))
        .and_then(|at| records.into_iter().nth(at))
        .ok_or_else(|| fail(ErrorKind::NotFound, format!("no device `{selector}`")))
}
