// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One preparation of an image (ADR 0029): a hidden device of the image starts, Android finishes the work of its
//! first start and powers off, the device's disk is kept.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::devices::DeviceState;
use luz_api::types::images::PrepareProgress;
use luz_library::ids::{now_ms, random_device_id};
use luz_library::images::{self, Image};
use luz_library::prepared::{self, Record};
use luz_library::records::{DeviceRecord, LiveState};
use luz_library::space;
use luz_runner::runtime::Launch;
use luz_runner::settling::Watch;
use luz_runner::spec::userdata_mib;
use luz_runner::supervisor::Supervisor;

use super::devices::run_failure;
use super::prepare::resource;
use super::{Context, memory};
use crate::prepares::Running;
use crate::service::{Failure, fail};

/// Who starts and stops the hidden devices.
const SERVICE: &str = "luzd";
/// A first start takes minutes on a slow host; past this the preparation gives up.
const BOOT_LIMIT: Duration = Duration::from_secs(10 * 60);
const POLL: Duration = Duration::from_millis(250);
const PROGRESS_EVERY: Duration = Duration::from_millis(500);
/// Room for what Android writes at its first start, beside the image's own content.
const GROWTH: u64 = 2 << 30;

/// One preparation. Dropping it leaves neither a process nor a work folder.
pub(super) struct Job<'a> {
    ctx: &'a Context<'a>,
    image: &'a Image,
    running: &'a Running<'a>,
    /// The hidden device; it is in no list and never has a network, so nothing of a user or an account gets into it.
    record: DeviceRecord,
    work: PathBuf,
    /// The last progress sent.
    sent: Option<(&'static str, u8, Instant)>,
}

impl<'a> Job<'a> {
    pub(super) fn new(
        ctx: &'a Context,
        image: &'a Image,
        running: &'a Running,
    ) -> Result<Job<'a>, Failure> {
        let id = random_device_id().map_err(resource)?;
        // `performance`: somebody waits for it, although nobody uses it (ADR 0030).
        // Its disk goes into devices anywhere: nothing in it tells where this computer is.
        let config = serde_json::json!({ "luz_config": "1.4", "time_zone": "Etc/UTC", "profile": "testing", "network": { "mode": "none" },
            "power_mode": "performance",
            "image": { "id": image.info.id, "version": image.info.version } });
        let config = serde_json::from_value(config)
            .map_err(|e| fail(ErrorKind::InternalError, e.to_string()))?;
        let work = prepared::work_folder(&ctx.service.dirs.prepared(), "work", &id);
        let record = DeviceRecord {
            name: format!("Preparing {}", image.info.id),
            id,
            labels: Default::default(),
            creator: SERVICE.into(),
            created_at_ms: now_ms(),
            config,
            adb_port: running.adb_port,
            prepared: false,
        };
        Ok(Job {
            ctx,
            image,
            running,
            record,
            work,
            sent: None,
        })
    }

    pub(super) fn run(&mut self) -> Result<(), Failure> {
        self.start()?;
        self.boot()?;
        self.settle()?;
        self.power_off()?;
        self.keep()
    }

    fn supervisor(&self) -> &Arc<Supervisor> {
        &self.ctx.service.prepares.supervisor
    }

    fn start(&mut self) -> Result<(), Failure> {
        self.report("boot", 0);
        memory::check(&self.record.config)?;
        std::fs::create_dir_all(&self.work).map_err(resource)?;
        let room = self.image.info.size_bytes + GROWTH;
        space::check(&self.work, room).map_err(|e| {
            let text = format!(
                "preparing the image needs {} MB on the disk",
                room / 1_000_000
            );
            fail(ErrorKind::Resource, text).with_detail(e.to_string())
        })?;
        let launch = Launch {
            record: &self.record,
            image: self.image,
            device_dir: self.work.clone(),
            layers: Vec::new(),
            cold: false,
            proxy: None,
            exit: None,
        };
        self.supervisor()
            .start(&launch, SERVICE, None)
            .map_err(run_failure)
    }

    /// Waits a moment; the device's state after it. Fails when the device ended or the preparation was cancelled.
    fn next(&self) -> Result<LiveState, Failure> {
        thread::sleep(POLL);
        self.running.check()?;
        let live = self.supervisor().live(&self.record.id);
        if live.is_stopped() {
            let why = live
                .error
                .unwrap_or_else(|| "the device ended on its own".into());
            return Err(fail(ErrorKind::NotSupported, "the image did not start").with_detail(why));
        }
        Ok(live)
    }

    fn boot(&mut self) -> Result<(), Failure> {
        let started = Instant::now();
        loop {
            let live = self.next()?;
            if live.state == DeviceState::Running {
                self.report("boot", 100);
                return Ok(());
            }
            if started.elapsed() > BOOT_LIMIT {
                let minutes = BOOT_LIMIT.as_secs() / 60;
                return Err(fail(
                    ErrorKind::Timeout,
                    format!("the image did not start in {minutes} minutes"),
                ));
            }
            self.report("boot", live.progress.map_or(0, |progress| progress.percent));
        }
    }

    /// Lets Android finish what it does after its first start.
    fn settle(&mut self) -> Result<(), Failure> {
        let booted = Instant::now();
        let runtime = self.supervisor().runtime().clone();
        let mut watch = Watch::new(runtime.settling());
        while !watch.done(booted.elapsed(), runtime.logged(&self.work)) {
            self.report("settle", watch.percent(booted.elapsed()));
            self.next()?;
        }
        self.report("settle", 100);
        Ok(())
    }

    /// Android powers off by itself: a disk cut off in the middle of its work is not kept.
    fn power_off(&mut self) -> Result<(), Failure> {
        self.report("stop", 0);
        let limit = self.supervisor().runtime().settling().power_off;
        let asked = Instant::now();
        self.supervisor()
            .stop(&self.record.id, SERVICE, limit)
            .map_err(run_failure)?;
        if asked.elapsed() >= limit {
            let text = format!("the device did not power off in {} s", limit.as_secs());
            return Err(fail(ErrorKind::Timeout, text));
        }
        self.report("stop", 100);
        self.running.check()
    }

    fn keep(&mut self) -> Result<(), Failure> {
        self.report("keep", 0);
        let size_bytes = space::used(&self.work.join(prepared::DISK)).map_err(resource)?;
        self.running.check()?;
        let service = self.ctx.service;
        // Somebody may have deleted or replaced the image's folder by hand meanwhile.
        let info = &self.image.info;
        let same = images::find(&service.settings.images_dir, &info.id).is_some_and(|now| {
            now.info.version == info.version && now.info.installed_at_ms == info.installed_at_ms
        });
        if !same {
            return Err(fail(
                ErrorKind::NotFound,
                "the image changed or went away meanwhile",
            )
            .with_detail(&info.id));
        }
        let record = Record {
            version: info.version.clone(),
            image_installed_at_ms: info.installed_at_ms,
            userdata_mib: userdata_mib(&self.record.config),
            prepared_at_ms: now_ms(),
            size_bytes,
        };
        {
            let _writing = service.prepares.writing();
            prepared::keep(&service.dirs.prepared(), &info.id, &self.work, &record)
                .map_err(resource)?;
        }
        self.report("keep", 100);
        Ok(())
    }

    /// `image.prepare_progress` on every stage change and whole stage, else at most twice a second.
    fn report(&mut self, stage: &'static str, percent: u8) {
        if let Some((last, shown, at)) = self.sent {
            let due = last != stage || percent == 100 || at.elapsed() >= PROGRESS_EVERY;
            if !due || (last == stage && shown == percent) {
                return;
            }
        }
        self.sent = Some((stage, percent, Instant::now()));
        let progress = PrepareProgress {
            image: self.image.info.id.clone(),
            version: self.image.info.version.clone(),
            stage: stage.into(),
            percent,
        };
        let event = Event::ImagePrepareProgress(progress);
        self.ctx.service.hub.broadcast(event);
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        let id = &self.record.id;
        if self.supervisor().running().contains(id) {
            let _ = self.supervisor().kill(id, SERVICE);
        }
        let _ = prepared::remove_work(&self.work);
    }
}
