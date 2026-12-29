// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The service's events to the windows: `device-state` (as the interface knows it), `devices-changed` when a
//! device appears, changes, goes (from any program) or reports trouble inside Android (`device.health`) or how it
//! draws (`device.graphics`; a fallback to the processor is also a `device-notice`), a device window closed when its
//! device stops (a lost GPU and the service's restart come as `cause` / `restart` of `device-state`); layers:
//! `layer-progress` while one is built, `layers-changed`; downloads: `pull-progress`; screen streams: `stream-state` (`stream.state` as is);
//! the LVMP events of devices with a window (`device_events`); prepared disks: `image-prepare-progress`, `image-updated`; the list of proxies: `proxies-changed`; `service-connected` each time the service is followed anew.

use std::thread;
use std::time::{Duration, Instant};

use luz_api::types::devices::DeviceState;
use luz_api_client::Client;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::service;
use crate::service::device_events;
use crate::service::views::{Progress, StateReport};
use crate::state::AppState;

pub const EVENT_STATE: &str = "device-state";
pub const EVENT_NOTICE: &str = "device-notice";
pub const EVENT_CHANGED: &str = "devices-changed";
/// A layer is being built (`layer.add_progress` as is) and the layer list changed.
pub const EVENT_LAYER_PROGRESS: &str = "layer-progress";
pub const EVENT_LAYERS_CHANGED: &str = "layers-changed";
/// An image is being imported (`image.import_progress` as is).
pub const EVENT_IMPORT_PROGRESS: &str = "image-import-progress";
/// A runtime pack or an image is being downloaded (`pull.progress` as is, lea/1 1.8).
pub const EVENT_PULL_PROGRESS: &str = "pull-progress";
/// A screen stream changed state (`stream.state` as is, ADR 0023).
pub const EVENT_STREAM: &str = "stream-state";
/// An image is being prepared (`image.prepare_progress` as is, ADR 0029).
pub const EVENT_PREPARE_PROGRESS: &str = "image-prepare-progress";
/// A preparation ended, with a disk or without, or a prepared disk was deleted (`image.updated` as is).
pub const EVENT_IMAGE_UPDATED: &str = "image-updated";
/// The list of proxies or a check in it changed (`proxy.changed`, ADR 0049).
pub const EVENT_PROXIES_CHANGED: &str = "proxies-changed";
/// The events are followed on a new connection: what was heard before may be over.
pub const EVENT_CONNECTED: &str = "service-connected";

const EVENTS: [&str; 19] = [
    "device.event",
    "device.state",
    "device.health",
    "device.graphics",
    "device.boot_progress",
    "device.added",
    "device.updated",
    "device.removed",
    "layer.add_progress",
    "layer.added",
    "layer.removed",
    "image.import_progress",
    "image.added",
    "image.removed",
    "image.prepare_progress",
    "image.updated",
    "proxy.changed",
    "pull.progress",
    "stream.state",
];
const RETRY: Duration = Duration::from_secs(2);
const IDLE: Duration = Duration::from_secs(5);
/// How soon a window that asks for its device's events is subscribed.
const TICK: Duration = Duration::from_millis(200);

/// Follows the service for the life of the application, connecting again whenever the connection ends.
pub fn listen(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("service-events".into())
        .spawn(move || {
            loop {
                if let Ok(client) = service::connect(&EVENTS) {
                    // The list may have changed while the manager was not connected.
                    let _ = app.emit(EVENT_CHANGED, ());
                    let _ = app.emit(EVENT_CONNECTED, ());
                    follow(&app, &client);
                }
                thread::sleep(RETRY);
            }
        });
}

fn follow(app: &AppHandle, client: &Client) {
    // The subscriptions belong to the connection: ask again for every open device window.
    app.state::<AppState>().watched.ask_again();
    let mut quiet = Instant::now();
    loop {
        device_events::subscribe(app, client);
        let asked = Instant::now();
        match client.next_event(TICK) {
            Some((event, params)) => {
                quiet = Instant::now();
                apply(app, &event, &params);
            }
            // Quiet, or the connection ended (then nothing is waited for): a cheap call tells which.
            None if quiet.elapsed() >= IDLE || asked.elapsed() < TICK / 2 => {
                if client.call("service.info", None).is_err() {
                    return;
                }
                quiet = Instant::now();
            }
            None => {}
        }
    }
}

fn apply(app: &AppHandle, event: &str, params: &Value) {
    let device = params["device"].as_str().unwrap_or_default().to_string();
    match event {
        "device.event" => device_events::apply(app, &device, params),
        "device.state" => {
            let Some(report) = state_report(device, params) else {
                return;
            };
            if report.state == DeviceState::Stopped {
                device_gone(app, &report.id);
            }
            let _ = app.emit(EVENT_STATE, report);
        }
        "device.boot_progress" => {
            let report = StateReport {
                id: device,
                state: DeviceState::Booting,
                boot_ms: None,
                error: None,
                progress: Some(Progress {
                    stage: params["stage"].as_str().unwrap_or("vm").into(),
                    percent: params["percent"].as_u64().unwrap_or(0).min(100) as u8,
                }),
                cause: None,
                restart: None,
            };
            let _ = app.emit(EVENT_STATE, report);
        }
        "device.graphics" => {
            if let Some(reason) = params["graphics"]["fallback"].as_str() {
                let message = format!(
                    "The graphics card is not used, Android draws on the processor: {reason}"
                );
                let _ = app.emit(EVENT_NOTICE, json!({ "id": device, "message": message }));
            }
            let _ = app.emit(EVENT_CHANGED, ());
        }
        "device.removed" => {
            device_gone(app, &device);
            let _ = app.emit(EVENT_CHANGED, ());
        }
        "layer.add_progress" => {
            let _ = app.emit(EVENT_LAYER_PROGRESS, params.clone());
        }
        "layer.added" | "layer.removed" => {
            let _ = app.emit(EVENT_LAYERS_CHANGED, ());
        }
        "image.import_progress" => {
            let _ = app.emit(EVENT_IMPORT_PROGRESS, params.clone());
        }
        "image.prepare_progress" => {
            let _ = app.emit(EVENT_PREPARE_PROGRESS, params.clone());
        }
        "image.updated" => {
            let _ = app.emit(EVENT_IMAGE_UPDATED, params.clone());
            let _ = app.emit(EVENT_CHANGED, ());
        }
        "proxy.changed" => {
            let _ = app.emit(EVENT_PROXIES_CHANGED, ());
        }
        "pull.progress" => {
            let _ = app.emit(EVENT_PULL_PROGRESS, params.clone());
        }
        "stream.state" => {
            let _ = app.emit(EVENT_STREAM, params.clone());
        }
        _ => {
            let _ = app.emit(EVENT_CHANGED, ());
        }
    }
}

/// `device.state` as the interface hears it; `cause` and `restart` come from lea/1 1.5 (ADR 0021).
fn state_report(device: String, params: &Value) -> Option<StateReport> {
    Some(StateReport {
        id: device,
        state: serde_json::from_value(params["state"].clone()).ok()?,
        boot_ms: params["boot_ms"].as_u64(),
        error: params["error"].as_str().map(str::to_string),
        progress: None,
        cause: serde_json::from_value(params["cause"].clone()).ok(),
        restart: serde_json::from_value(params["restart"].clone()).ok(),
    })
}

/// A device that stopped or went: its window closes and its control channel ends.
fn device_gone(app: &AppHandle, id: &str) {
    if let Some(window) = app.get_webview_window(&crate::windows::device_label(id)) {
        let _ = window.close();
    }
    app.state::<AppState>().drop_control(id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use luz_api::types::devices::StopCause;

    #[test]
    fn a_lost_gpu_and_the_restart_reach_the_interface() {
        let lost = json!({ "device": "a", "state": "stopped", "error": "device lost", "cause": "gpu_lost" });
        let report = state_report("a".into(), &lost).unwrap();
        assert_eq!(
            (report.state, report.cause, report.restart),
            (DeviceState::Stopped, Some(StopCause::GpuLost), None)
        );

        let restart = json!({ "device": "a", "state": "starting", "restart": { "attempt": 2, "of": 3, "after_ms": 15000 } });
        let report = serde_json::to_value(state_report("a".into(), &restart).unwrap()).unwrap();
        assert_eq!(
            report["restart"],
            json!({ "attempt": 2, "of": 3, "after_ms": 15000 })
        );
        assert_eq!(report["cause"], Value::Null);

        let older = json!({ "device": "a", "state": "running", "boot_ms": 30000 });
        let report = state_report("a".into(), &older).unwrap();
        assert_eq!(
            (report.cause, report.restart, report.boot_ms),
            (None, None, Some(30000))
        );
        assert!(state_report("a".into(), &json!({ "state": "unknown" })).is_none());
    }
}
