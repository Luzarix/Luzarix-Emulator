// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The application's shared state: the link to the `luzd` service, the devices' control channels and the
//! screen views.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use luz_api::types::devices::DeviceInfo;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};
use crate::library::settings::Settings;
use crate::lvmp::Client;
use crate::runtime::control::{self, ControlCommand};
use crate::screen::ScreenView;
use crate::service::ServiceLink;
use crate::service::device_events::Watched;
use crate::service::events::EVENT_NOTICE;

const CONTROL_CONNECT: Duration = Duration::from_secs(5);

pub struct AppState {
    pub config_dir: PathBuf,
    settings: Mutex<Settings>,
    pub service: ServiceLink,
    /// Control channels by device id: input and actions over the device's own LVMP endpoint.
    controls: Mutex<HashMap<String, Sender<ControlCommand>>>,
    /// Screen views by device id; touched on the UI thread only.
    pub screens: Mutex<HashMap<String, ScreenView>>,
    /// The device windows' events and how their pictures are turned.
    pub watched: Watched,
    /// The setting "Share the clipboard with devices", as the control threads read it.
    share_clipboard: Arc<AtomicBool>,
    app: AppHandle,
}

#[derive(Clone, Serialize)]
struct Notice {
    id: String,
    message: String,
    tone: control::Tone,
}

impl AppState {
    pub fn new(config_dir: PathBuf, settings: Settings, app: AppHandle) -> AppState {
        AppState {
            share_clipboard: Arc::new(AtomicBool::new(settings.share_clipboard)),
            watched: Watched::default(),
            config_dir,
            settings: Mutex::new(settings),
            service: ServiceLink::default(),
            controls: Mutex::new(HashMap::new()),
            screens: Mutex::new(HashMap::new()),
            app,
        }
    }

    pub fn settings(&self) -> AppResult<Settings> {
        Ok(self.lock_settings()?.clone())
    }

    pub fn replace_settings(&self, settings: Settings) -> AppResult<()> {
        settings.save(&self.config_dir)?;
        self.share_clipboard.store(settings.share_clipboard, Ordering::Relaxed);
        *self.lock_settings()? = settings;
        Ok(())
    }

    fn lock_settings(&self) -> AppResult<MutexGuard<'_, Settings>> {
        self.settings.lock().map_err(|_| AppError::runtime("settings lock"))
    }

    pub fn shares_clipboard(&self) -> bool {
        self.share_clipboard.load(Ordering::Relaxed)
    }

    /// One device as the service has it.
    pub fn device(&self, id: &str) -> AppResult<DeviceInfo> {
        self.service.call_as("devices.get", Some(json!({ "device": id })))
    }

    /// The device's control channel, opened on first use (the device must be running).
    pub fn control(&self, id: &str) -> AppResult<Sender<ControlCommand>> {
        let mut controls = self.controls.lock().map_err(|_| AppError::runtime("controls lock"))?;
        if let Some(sender) = controls.get(id) {
            return Ok(sender.clone());
        }
        let endpoint = self.service.call("device.endpoint", Some(json!({ "device": id })))?;
        let pipe = endpoint["lvmp"].as_str().unwrap_or_default();
        let client = Client::connect(pipe, &[], CONTROL_CONNECT).map_err(|e| AppError::control(e.to_string()))?;
        let app = self.app.clone();
        let device = id.to_string();
        let notice = Box::new(move |message, tone| {
            let _ = app.emit(EVENT_NOTICE, Notice { id: device.clone(), message, tone });
        });
        let sender = control::start(client, notice, self.share_clipboard.clone());
        controls.insert(id.into(), sender.clone());
        Ok(sender)
    }

    /// Sends a command to the device; a channel that ended is opened again once.
    pub fn command(&self, id: &str, command: ControlCommand) -> AppResult<()> {
        if self.control(id)?.send(command.clone()).is_ok() {
            return Ok(());
        }
        self.drop_control(id);
        self.control(id)?
            .send(command)
            .map_err(|_| AppError::control("The device's control channel is closed"))
    }

    /// Forgets a device's control channel (it stopped or was deleted).
    pub fn drop_control(&self, id: &str) {
        if let Ok(mut controls) = self.controls.lock() {
            controls.remove(id);
        }
    }
}
