// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the service keeps of its downloads (ADR 0028): the verified catalog per source, the running pulls
//! with their cancel flags (one per item), and the throttled `pull.progress` events.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::catalog::{PackKind, PullProgress};
use luz_fetch::Fetcher;
use luz_fetch::catalog::Catalog;
use luz_fetch::error::{FetchError, FetchErrorKind};
use luz_fetch::install::Stage;
use luz_library::downloads::Downloads;
use luz_library::ids::now_ms;

use crate::hub::Hub;
use crate::methods::Context;
use crate::service::{Failure, fail};

const PROGRESS_EVERY: Duration = Duration::from_millis(500);

#[derive(Default)]
struct State {
    /// Source → its verified catalog and when it was downloaded.
    catalogs: HashMap<String, (Catalog, u64)>,
    /// Item (`<id>@<version>`) → its running pull.
    running: HashMap<String, Entry>,
}

struct Entry {
    /// The connection that asked for it.
    client: u64,
    cancel: Arc<AtomicBool>,
}

/// The service's downloads.
#[derive(Default)]
pub struct Pulls {
    state: Mutex<State>,
}

/// The fetcher of the user's download settings.
pub(crate) fn fetcher(ctx: &Context) -> Result<Fetcher, Failure> {
    let downloads = Downloads::load(&ctx.service.dirs.config);
    Fetcher::new(&downloads.source, &downloads.trusted_keys).map_err(failure)
}

impl Pulls {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The catalog of `fetcher`'s source: the one kept since the last download unless `refresh`.
    pub(crate) fn catalog(
        &self,
        fetcher: &Fetcher,
        refresh: bool,
    ) -> Result<(Catalog, u64), Failure> {
        if !refresh && let Some(kept) = self.state().catalogs.get(fetcher.source()) {
            return Ok(kept.clone());
        }
        let kept = (fetcher.catalog().map_err(failure)?, now_ms());
        self.state()
            .catalogs
            .insert(fetcher.source().to_string(), kept.clone());
        Ok(kept)
    }

    /// Registers a pull of `item` for the connection `client`; `busy` while another one runs.
    pub(crate) fn start(&self, item: &str, client: u64) -> Result<Running<'_>, Failure> {
        let mut state = self.state();
        if state.running.contains_key(item) {
            return Err(fail(ErrorKind::Busy, "the item is being pulled").with_detail(item));
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let entry = Entry {
            client,
            cancel: cancel.clone(),
        };
        state.running.insert(item.to_string(), entry);
        Ok(Running {
            pulls: self,
            item: item.to_string(),
            cancel,
        })
    }

    /// Asks the running pull of `item` to stop; `not_found` when none runs.
    pub(crate) fn cancel(&self, item: &str) -> Result<(), Failure> {
        match self.state().running.get(item) {
            Some(entry) => {
                entry.cancel.store(true, Ordering::SeqCst);
                Ok(())
            }
            None => Err(fail(ErrorKind::NotFound, "no pull of the item runs").with_detail(item)),
        }
    }

    /// The connection `client` ended: nobody waits for its pulls; a later pull goes on from what they downloaded.
    pub(crate) fn client_gone(&self, client: u64) {
        for entry in self.state().running.values() {
            if entry.client == client {
                entry.cancel.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// A running pull of one item; dropping it ends the registration.
pub(crate) struct Running<'a> {
    pulls: &'a Pulls,
    item: String,
    pub cancel: Arc<AtomicBool>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.pulls.state().running.remove(&self.item);
    }
}

/// `pull.progress` at most twice a second and on every stage change.
pub(crate) struct Reporter {
    hub: Arc<Hub>,
    item: String,
    kind: PackKind,
    last: Option<(Stage, Instant)>,
}

impl Reporter {
    pub(crate) fn new(ctx: &Context, item: &str, kind: PackKind) -> Reporter {
        Reporter {
            hub: ctx.service.hub.clone(),
            item: item.to_string(),
            kind,
            last: None,
        }
    }

    pub(crate) fn report(&mut self, stage: Stage, bytes: u64, total: u64) {
        let due = match self.last {
            Some((last, at)) => last != stage || at.elapsed() >= PROGRESS_EVERY || bytes == total,
            None => true,
        };
        if !due {
            return;
        }
        self.last = Some((stage, Instant::now()));
        let percent = (bytes.saturating_mul(100) / total.max(1)).min(100) as u8;
        self.hub.broadcast(Event::PullProgress(PullProgress {
            item: self.item.clone(),
            kind: self.kind,
            stage: stage.name().into(),
            percent,
            bytes,
            total,
        }));
    }
}

/// A download error as lea/1 states it: `download` with the address, `resource` for the disk, `cancelled`.
pub(crate) fn failure(error: FetchError) -> Failure {
    let kind = match error.kind {
        FetchErrorKind::Network
        | FetchErrorKind::Mismatch
        | FetchErrorKind::Signature
        | FetchErrorKind::Format => ErrorKind::Download,
        FetchErrorKind::Io => ErrorKind::Resource,
        FetchErrorKind::Cancelled => ErrorKind::Cancelled,
    };
    let failure = fail(kind, error.message);
    match error.url {
        Some(url) => failure.with_detail(url),
        None => failure,
    }
}
