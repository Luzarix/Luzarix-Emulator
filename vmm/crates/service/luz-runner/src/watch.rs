// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The watch thread of one running device: connects to its LVMP, follows boot and state events, notices
//! the end of its runtime and reports why it ended.

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use luz_api::types::devices::{
    BootProgress, DeviceBootProgress, DeviceGraphics, DeviceHealth, DeviceState, HealthIssue,
    HealthKind, StateChange, StopCause, VmGraphics,
};
use luz_control::protocol::EVENTS;
use serde_json::Value;

use crate::lvmp::Lvmp;
use crate::supervisor::{Session, Supervisor};
use end::{Goodbye, runtime_crashed, unasked_end, why_it_ended};

#[path = "watch_end.rs"]
mod end;

const STATUS_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(250);

pub(crate) fn watch(supervisor: &Supervisor, session: &Arc<Session>) {
    let outcome = follow(supervisor, session);
    let runtime = &supervisor.runtime;
    while runtime.alive(session.pid) {
        thread::sleep(POLL);
    }
    let stop_by = session.stop_by.lock().ok().and_then(|by| by.clone());
    // A known cause of an end on its own (ADR 0021, 0046); a stop somebody asked for has none.
    let forced = session.forced.lock().ok().and_then(|forced| *forced);
    let forced = stop_by.is_none().then_some(forced).flatten();
    let told = runtime.end_cause(&session.device_dir);
    let crashed = runtime_crashed(&outcome, booted(session), &session.device_dir);
    let ended = match forced {
        Some(cause) => Some((cause, booted(session))),
        None if stop_by.is_some() => None,
        None => told.or(crashed.then_some((StopCause::VmFailed, true))),
    };
    let error = stop_by.is_none().then(|| {
        let written = runtime.last_error(&session.device_dir);
        let known = unasked_end(&session.device_dir);
        why_it_ended(outcome, booted(session), told.is_some(), known, written)
    });
    let mut error = error.flatten();
    if forced.is_some() {
        error = Some("the device did not respond and was ended (recovery.when_frozen)".into());
    }
    let started_by = session
        .live
        .lock()
        .ok()
        .and_then(|live| live.started_by.clone())
        .unwrap_or_default();
    let (boot_ms, health, graphics) = session
        .live
        .lock()
        .map(|live| (live.boot_ms, live.health.clone(), live.graphics.clone()))
        .unwrap_or_default();
    supervisor.finish(session);
    if let Ok(mut history) = supervisor.history.lock() {
        let mut last = luz_library::records::LiveState::stopped();
        last.boot_ms = boot_ms;
        last.error.clone_from(&error);
        last.health = health;
        last.graphics = graphics;
        history.insert(session.id.clone(), last);
    }
    supervisor.reporter.state(StateChange {
        device: session.id.clone(),
        state: DeviceState::Stopped,
        by: stop_by,
        boot_ms: None,
        error,
        cause: ended.map(|(cause, _)| cause),
        restart: None,
    });
    let handler = supervisor.on_end.lock().ok().and_then(|slot| slot.clone());
    if let (Some((cause, booted)), Some(handler)) = (ended, handler) {
        handler(&session.id, cause, booted, &started_by);
    }
}

fn booted(session: &Session) -> bool {
    session.live.lock().is_ok_and(|live| live.boot_ms.is_some())
}

/// Connects, learns where the boot is, then follows events until the connection ends.
fn follow(supervisor: &Supervisor, session: &Arc<Session>) -> Result<Goodbye, String> {
    let (sender, events) = mpsc::channel();
    let lvmp = Arc::new(connect(supervisor, session, sender)?);
    if let Ok(mut slot) = session.lvmp.lock() {
        *slot = Some(lvmp.clone());
    }
    let status = lvmp
        .call("vm.status", None, None, STATUS_TIMEOUT)
        .map_err(|e| e.message)?;
    if let Ok(mut live) = session.live.lock() {
        live.restored = serde_json::from_value(status["restored"].clone()).unwrap_or_default();
    }
    if status["boot_completed"].as_bool().unwrap_or(false) {
        set_state(supervisor, session, DeviceState::Running, None, None);
    } else {
        set_state(supervisor, session, DeviceState::Booting, None, None);
    }
    note_graphics(supervisor, session, &status["graphics"]);
    adopt_health(session, &lvmp);
    let mut goodbye = Goodbye::Silent;
    while let Ok(Some((event, params))) = events.recv() {
        match event.as_str() {
            "vm.boot_progress" => set_progress(supervisor, session, &params),
            "vm.health_issue" => note_health(supervisor, session, &params),
            "vm.boot_completed" => {
                set_state(
                    supervisor,
                    session,
                    DeviceState::Running,
                    params["boot_ms"].as_u64(),
                    None,
                );
            }
            _ => {}
        }
        supervisor.reporter.lvmp_event(&session.id, &event, &params);
        if event == "vm.state_changed" && params["state"] == "stopped" {
            goodbye = Goodbye::Said;
            break;
        }
    }
    if let Ok(mut slot) = session.lvmp.lock() {
        *slot = None;
    }
    lvmp.close();
    Ok(goodbye)
}

/// Connects as soon as the runtime opens its control channel, for as long as its process lives: one that gives a saved
/// state up after two minutes and boots opens it only then, and a device nobody listens to stays "starting" for ever.
fn connect(
    supervisor: &Supervisor,
    session: &Session,
    sender: mpsc::Sender<Option<(String, Value)>>,
) -> Result<Lvmp, String> {
    let endpoint = supervisor.runtime.endpoint(&session.id);
    let events: Vec<&str> = EVENTS.iter().map(|entry| entry.name).collect();
    loop {
        let sender = sender.clone();
        let handler = Box::new(move |event| {
            let _ = sender.send(event);
        });
        match Lvmp::connect(&endpoint, &events, Duration::from_secs(2), handler) {
            Ok(lvmp) => return Ok(lvmp),
            Err(error) if !supervisor.runtime.alive(session.pid) => {
                return Err(format!("no control channel: {}", error.message));
            }
            Err(_) => thread::sleep(POLL),
        }
    }
}

/// Moves the device to `state` and reports it; a stopping device only moves on to stopped.
pub(crate) fn set_state(
    supervisor: &Supervisor,
    session: &Session,
    state: DeviceState,
    boot_ms: Option<u64>,
    error: Option<String>,
) {
    let by = {
        let Ok(mut live) = session.live.lock() else {
            return;
        };
        if live.state == DeviceState::Stopping && state != DeviceState::Stopped {
            return;
        }
        live.state = state;
        if state != DeviceState::Booting {
            live.progress = None;
        }
        if boot_ms.is_some() {
            live.boot_ms = boot_ms;
        }
        live.error.clone_from(&error);
        match state {
            DeviceState::Stopping => session.stop_by.lock().ok().and_then(|by| by.clone()),
            _ => None,
        }
    };
    supervisor.reporter.state(StateChange {
        device: session.id.clone(),
        state,
        by,
        boot_ms,
        error,
        cause: None,
        restart: None,
    });
}

/// A boot progress event: kept while booting and passed on.
fn set_progress(supervisor: &Supervisor, session: &Session, params: &Value) {
    let progress = BootProgress {
        stage: params["stage"].as_str().unwrap_or("vm").into(),
        percent: params["percent"].as_u64().unwrap_or(0).min(100) as u8,
        elapsed_ms: params["elapsed_ms"].as_u64().unwrap_or(0),
        expected_ms: params["expected_ms"].as_u64().unwrap_or(0),
    };
    let Ok(mut live) = session.live.lock() else {
        return;
    };
    if live.state != DeviceState::Booting {
        return;
    }
    live.progress = Some(progress.clone());
    drop(live);
    supervisor.reporter.progress(DeviceBootProgress {
        device: session.id.clone(),
        stage: progress.stage,
        percent: progress.percent,
        elapsed_ms: progress.elapsed_ms,
        expected_ms: progress.expected_ms,
    });
}

/// How the instance draws (LVMP 1.8 `vm.status` `graphics`): kept and passed on once; older runtimes have none.
fn note_graphics(supervisor: &Supervisor, session: &Session, value: &Value) {
    let Ok(graphics) = serde_json::from_value::<VmGraphics>(value.clone()) else {
        return;
    };
    if let Ok(mut live) = session.live.lock() {
        if live.graphics.as_ref() == Some(&graphics) {
            return;
        }
        live.graphics = Some(graphics.clone());
    }
    supervisor.reporter.graphics(DeviceGraphics {
        device: session.id.clone(),
        graphics,
    });
}

/// The issues a runtime already counted (a service that restarted while the device ran); LVMP 1.6, older runtimes
/// have none.
fn adopt_health(session: &Session, lvmp: &Lvmp) {
    let Ok(report) = lvmp.call("vm.health", None, None, STATUS_TIMEOUT) else {
        return;
    };
    let issues: Vec<HealthIssue> =
        serde_json::from_value(report["issues"].clone()).unwrap_or_default();
    if let Ok(mut live) = session.live.lock() {
        for issue in issues.into_iter().rev() {
            live.note_health(issue);
        }
    }
}

/// A health issue event: kept in the device's live state and passed on as `device.health`.
fn note_health(supervisor: &Supervisor, session: &Session, params: &Value) {
    let Ok(issue) = serde_json::from_value::<HealthIssue>(params.clone()) else {
        return;
    };
    let frozen = issue.kind == HealthKind::NotResponding;
    if let Ok(mut live) = session.live.lock() {
        live.note_health(issue.clone());
    }
    supervisor.reporter.health(DeviceHealth {
        device: session.id.clone(),
        issue,
    });
    let handler = supervisor
        .on_frozen
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    if let (true, Some(handler)) = (frozen, handler) {
        handler(&session.id);
    }
}
