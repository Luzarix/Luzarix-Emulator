// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the host sets in Android after every boot, through the agent: the identity of a clone, the on-screen keyboard,
//! the screen kept on, the time zone, the network; then the loops that follow the guest (sensors in use, render rate, health).

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use luz_agent::events::{self, Change};
use luz_agent::screen::{ScreenKeeper, WAKE_KEY};
use luz_agent::{Agent, AgentError, AgentErrorKind, CALL_TIMEOUT, EVENTS_PORT, TRANSFER_PORT, ime};
use luz_control::protocol::Event;
use luz_control::protocol::types::agent::ClipboardChange;
use luz_device::assemble::IDENTITY_RESET;
use luz_device::device::Device;
use luz_hal_host::sensors::ActiveSensor;
use luz_signals::netconditions;
use luz_signals::random::os_u64;
use serde_json::{Value, json};

use super::parts::{Parts, lock};
use super::{frozen, memory, power, spawn, through_agent};

/// How often the sensor loop asks which sensors Android's clients switched on.
const SENSORS_EVERY: Duration = Duration::from_secs(5);
/// The same on a device nobody uses (ADR 0054).
const SENSORS_IDLE_EVERY: Duration = Duration::from_secs(15);
const AGENT_WAIT: Duration = Duration::from_secs(60);

/// Runs on its own thread once Android reported the boot complete.
pub fn settle(parts: &Arc<Parts>, device: &Arc<Device>) {
    if parts.agent.connect(AGENT_WAIT) {
        if !device.spec.root {
            without_root(parts, device);
        }
        if let Err(error) = settings(parts, device) {
            (parts.log)(&format!("agent settings: {error}"));
        }
        let follower = parts.clone();
        spawn("sensors-clients", move || follow_sensors(&follower));
        // An older agent does not listen there.
        if parts.agent.hello().get("events_port").is_some() {
            let (follower, device) = (parts.clone(), device.clone());
            spawn("agent-events", move || follow_window(&follower, &device));
        }
        if device.spec.return_memory {
            let follower = parts.clone();
            spawn("memory-return", move || memory::follow(&follower));
        }
        let render = parts.clone();
        spawn("render-rate", move || {
            render.power.render.run(&render.stopping);
        });
    } else {
        (parts.log)("no luzarix-agent in the image; settings through the console");
        device
            .console
            .send("su 0 settings put secure show_ime_with_hard_keyboard 1");
    }
    let (used, viewers) = (parts.clone(), through_agent::viewers(&device.spec));
    spawn("processor-share", move || power::follow(&used, &viewers));
    let (watched, frozen_device) = (parts.clone(), device.clone());
    spawn("frozen-watch", move || {
        frozen::watch(&watched, &frozen_device)
    });
    parts.health.run(&parts.stopping);
}

/// Gives Android the ADB key of the computer's user as soon as the agent answers, long before the boot is over: the
/// image's adbd serves nobody else (ADR 0051). In a session of its own, as the boot has other work for the agent; an
/// image whose agent has no such port gets the key after the boot, as before.
pub fn trust_computer(parts: &Parts, device: &Device) {
    let session = parts.own_session(TRANSFER_PORT);
    if session.is_absent() {
        return;
    }
    while !session.connect(AGENT_WAIT) {
        if parts.stopping.is_set() || device.console.booted() {
            return;
        }
    }
    let params = json!({"key": device.spec.adb_public_key.trim()});
    if let Err(error) = session.call("adb.trust", params, CALL_TIMEOUT) {
        (parts.log)(&format!("adb: the computer's key: {error}"));
    }
}

/// A device whose root is switched off (ADR 0030): the console has no `su` to write the host's ADB key with, so the
/// agent does; and the log says when the image did not close root.
fn without_root(parts: &Parts, device: &Device) {
    let key = device.spec.adb_public_key.trim();
    let calls = [
        ("adb.trust", json!({"key": key})),
        ("root.state", json!({})),
    ];
    for (method, params) in calls.into_iter().skip(usize::from(key.is_empty())) {
        match parts.agent.call(method, params, CALL_TIMEOUT) {
            Ok(state) if state.get("open").and_then(Value::as_bool) == Some(true) => {
                (parts.log)(&format!("root: switched off, but still open: {state}"));
            }
            Ok(_) => {}
            Err(error) => (parts.log)(&format!("root: {method}: {error}")),
        }
    }
}

fn put_secure(parts: &Parts, key: &str, value: &str) -> Result<Value, AgentError> {
    let params = json!({"namespace": "secure", "key": key, "value": value});
    parts.agent.call("settings.put", params, CALL_TIMEOUT)
}

fn settings(parts: &Arc<Parts>, device: &Arc<Device>) -> Result<(), AgentError> {
    let marker = device.spec.file(IDENTITY_RESET);
    if marker.exists() {
        // The device-wide Android ID came with the source's userdata (the per-app ones were dropped at boot,
        // luzarix-board.rc); Android's own form: a random 64-bit hex.
        put_secure(parts, "android_id", &format!("{:x}", os_u64()))?;
        let _ = fs::remove_file(&marker);
        (parts.log)("identity reset done (first boot of a clone)");
    }
    // The board's keyboards are physical keyboards to Android, which then hides the on-screen one; a phone keeps it.
    put_secure(parts, "show_ime_with_hard_keyboard", "1")?;
    if let Err(error) = ime::start(parts.agent.clone(), parts.log.clone()) {
        (parts.log)(&format!("input method: {error}"));
    }
    if parts.keep_screen_on {
        keep_screen_on(parts, device);
    }
    match parts.region.settle(&*parts.agent, parts.modem().is_some()) {
        Ok(None) => {}
        Ok(Some(zone)) => (parts.log)(&format!("time zone: {zone}")),
        Err(error) => (parts.log)(&format!("time zone: {error}")),
    }
    network(parts)
}

fn keep_screen_on(parts: &Arc<Parts>, device: &Arc<Device>) {
    let keyboard = parts.keyboard.clone();
    let wake = Box::new(move || keyboard.key(WAKE_KEY, false));
    let power = parts.power.clone();
    let idle = Box::new(move || power.idle());
    let keeper = ScreenKeeper::new(parts.agent.clone(), wake, idle, parts.log.clone());
    let stopped = keeper.clone();
    // A display that goes off because the device shuts down is not woken again.
    device.when_stopping(Box::new(move || stopped.stop()));
    if let Err(error) = keeper.start() {
        (parts.log)(&format!("screen: {error}"));
    }
}

fn network(parts: &Arc<Parts>) -> Result<(), AgentError> {
    let params = luz_signals::network::agent_params(&parts.net);
    let result = parts
        .agent
        .call("network.setup", params, Duration::from_secs(90))?;
    (parts.log)(&format!("network: {result}"));
    let mut conditions = lock(&parts.conditions);
    let automatic = conditions.choice.get("auto").and_then(Value::as_bool) == Some(true);
    if (!automatic || !conditions.target().is_empty())
        && let Err(error) = conditions.apply()
    {
        (parts.log)(&format!("net conditions: {error}"));
    }
    drop(conditions);
    if let Err(error) = netconditions::watch(parts.conditions.clone()) {
        (parts.log)(&format!("net conditions: {error}"));
    }
    Ok(())
}

/// Tells the clients how Android turned the picture and that an app copied something (ADR 0035).
fn follow_window(parts: &Parts, device: &Device) {
    let session = parts.own_session(EVENTS_PORT);
    events::follow(&session, &parts.stopping, &|change| match change {
        Change::Turned(turns) => device.turned(turns),
        Change::Copied {
            characters,
            sensitive,
        } => device
            .notifier
            .notify(Event::AgentClipboardChanged(ClipboardChange {
                characters,
                sensitive,
            })),
    });
}

/// The sensor loop at the rate Android's clients ask (agent `sensors.active`); an older agent: 100 Hz.
fn follow_sensors(parts: &Parts) {
    let mut asked: Option<Instant> = None;
    while !parts.stopping.wait(SENSORS_EVERY) {
        if parts.power.idle() && asked.is_some_and(|at| at.elapsed() < SENSORS_IDLE_EVERY) {
            continue;
        }
        asked = Some(Instant::now());
        let active = parts
            .agent
            .call("sensors.active", json!({}), Duration::from_secs(10));
        match active {
            Ok(mut answer) => {
                let sensors = answer.get_mut("sensors").map(Value::take);
                let sensors =
                    sensors.and_then(|s| serde_json::from_value::<Vec<ActiveSensor>>(s).ok());
                parts.sensors.set_active(sensors.as_deref());
            }
            Err(error) => {
                parts.sensors.set_active(None);
                if error.kind == AgentErrorKind::NotSupported {
                    return;
                }
            }
        }
    }
}
