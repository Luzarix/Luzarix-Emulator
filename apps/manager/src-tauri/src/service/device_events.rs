// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The LVMP events of the devices that have a window, through the service's event connection (`device.subscribe` of
//! lea/1): the picture turned, an app copied a text, the sound or the cameras changed. A runtime or an image without them sends none.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use luz_api_client::Client;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

/// `{id, turns}`: how the picture is turned on the device's panel.
pub const EVENT_DISPLAY: &str = "device-display";
/// `{id, state, problem}`: `audio.status` of a device, or why there is none.
pub const EVENT_AUDIO: &str = "device-audio";
/// `{id, state, unsupported}`: `camera.status` of a device; `unsupported`: its image shows only its own picture.
pub const EVENT_CAMERA: &str = "device-camera";

const WANTED: [&str; 4] = ["display.changed", "agent.clipboard_changed", "audio.changed", "camera.changed"];

#[derive(Default)]
struct Windows {
    /// Device id of every open device window → the turns of its picture.
    turns: HashMap<String, u8>,
    /// Devices whose subscription the event thread still has to set.
    pending: HashSet<String>,
}

#[derive(Default)]
pub struct Watched(Mutex<Windows>);

impl Watched {
    fn lock(&self) -> MutexGuard<'_, Windows> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A window shows the device, which runs: subscribe (again) and read its state.
    pub fn watch(&self, id: &str) {
        let mut windows = self.lock();
        windows.turns.entry(id.into()).or_insert(0);
        windows.pending.insert(id.into());
    }

    /// The device's window went.
    pub fn forget(&self, id: &str) {
        let mut windows = self.lock();
        if windows.turns.remove(id).is_some() {
            windows.pending.insert(id.into());
        }
    }

    pub fn ask_again(&self) {
        let mut windows = self.lock();
        let open: Vec<String> = windows.turns.keys().cloned().collect();
        windows.pending.extend(open);
    }

    pub fn turns(&self, id: &str) -> u8 {
        self.lock().turns.get(id).copied().unwrap_or(0)
    }

    /// The devices to subscribe (`true`) or to drop, once.
    fn take_pending(&self) -> Vec<(String, bool)> {
        let mut windows = self.lock();
        let pending: Vec<String> = windows.pending.drain().collect();
        pending.into_iter().map(|id| (id.clone(), windows.turns.contains_key(&id))).collect()
    }

    /// Records the turns of a watched device; `false` when it has no window.
    fn turn(&self, id: &str, turns: u8) -> bool {
        self.lock().turns.get_mut(id).map(|held| *held = turns).is_some()
    }
}

/// Sets the subscriptions windows asked for on the event connection, then reads what each device is like now.
pub fn subscribe(app: &AppHandle, client: &Client) {
    for (id, open) in app.state::<AppState>().watched.take_pending() {
        let events: &[&str] = if open { &WANTED } else { &[] };
        let params = json!({ "device": id, "events": events });
        if client.call("device.subscribe", Some(params)).is_ok() && open {
            let app = app.clone();
            thread::spawn(move || read(&app, &id));
        }
    }
}

/// One `device.call`; the params and the result are never logged (a clipboard is one of them).
fn call(app: &AppHandle, id: &str, method: &str) -> Result<Value, String> {
    let params = json!({ "device": id, "method": method, "params": {} });
    let answer = app.state::<AppState>().service.request("device.call", Some(params));
    answer.map_err(|error| error.message)
}

fn read(app: &AppHandle, id: &str) {
    if let Ok(list) = call(app, id, "display.info") {
        display(app, id, &list["displays"][0]);
    }
    match call(app, id, "audio.status") {
        Ok(state) => audio(app, id, &state, None),
        Err(problem) => audio(app, id, &Value::Null, Some(problem)),
    }
    read_camera(app, id);
}

fn read_camera(app: &AppHandle, id: &str) {
    let params = json!({ "device": id, "method": "camera.status", "params": {} });
    match app.state::<AppState>().service.request("device.call", Some(params)) {
        Ok(state) => camera(app, id, &state, false),
        Err(error) if lacks_cameras(&error.kind) => camera(app, id, &Value::Null, true),
        // Not known now: the button waits for the next event.
        Err(_) => {}
    }
}

/// An image without the feature, or a runtime from before the method.
fn lacks_cameras(kind: &str) -> bool {
    matches!(kind, "not_supported" | "method_not_found")
}

fn camera(app: &AppHandle, id: &str, state: &Value, unsupported: bool) {
    let _ = app.emit(EVENT_CAMERA, json!({ "id": id, "state": state, "unsupported": unsupported }));
}

/// An LVMP event of a subscribed device (`device.event`).
pub fn apply(app: &AppHandle, id: &str, params: &Value) {
    let payload = &params["params"];
    match params["event"].as_str().unwrap_or_default() {
        "display.changed" => display(app, id, payload),
        "audio.changed" => audio(app, id, payload, None),
        "camera.changed" => camera(app, id, payload, false),
        "agent.clipboard_changed" => {
            let sensitive = payload["sensitive"].as_bool().unwrap_or(true);
            let characters = payload["characters"].as_u64().unwrap_or(0);
            if takes(app.state::<AppState>().shares_clipboard(), sensitive, characters) {
                take_clipboard(app, id);
            }
        }
        _ => {}
    }
}

/// Whether a text an app copied goes to the computer (ADR 0035; the window's focus is checked besides).
fn takes(share: bool, sensitive: bool, characters: u64) -> bool {
    share && !sensitive && characters > 0
}

/// Takes the turns of a `display.info` entry to the screen and the window.
pub fn display(app: &AppHandle, id: &str, info: &Value) {
    let turns = turns_of(info);
    if !app.state::<AppState>().watched.turn(id, turns) {
        return;
    }
    let (handle, device) = (app.clone(), id.to_string());
    let _ = app.run_on_main_thread(move || {
        if let Some(screen) = handle.state::<AppState>().screens.lock().ok().as_ref().and_then(|s| s.get(&device)) {
            screen.set_turns(turns);
        }
    });
    let _ = app.emit(EVENT_DISPLAY, json!({ "id": id, "turns": turns }));
}

fn turns_of(info: &Value) -> u8 {
    (info["turns"].as_u64().unwrap_or(0) % 4) as u8
}

fn audio(app: &AppHandle, id: &str, state: &Value, problem: Option<String>) {
    let _ = app.emit(EVENT_AUDIO, json!({ "id": id, "state": state, "problem": problem }));
}

/// The device's text into the computer's clipboard, only while the device's window has the focus.
#[cfg(windows)]
fn take_clipboard(app: &AppHandle, id: &str) {
    let (app, id) = (app.clone(), id.to_string());
    thread::spawn(move || {
        let Some(window) = app.get_webview_window(&crate::windows::device_label(&id)) else { return };
        let Ok(owner) = window.hwnd().map(|hwnd| hwnd.0 as isize) else { return };
        if !crate::screen::in_front(owner) {
            return;
        }
        let Ok(answer) = call(&app, &id, "agent.clipboard.get") else { return };
        let Some(text) = answer["text"].as_str().filter(|text| !text.is_empty()).map(str::to_string) else { return };
        // On the window's own thread: it becomes the clipboard's owner; the focus may have moved meanwhile.
        let _ = app.run_on_main_thread(move || {
            if crate::screen::in_front(owner) {
                crate::screen::set_clipboard(owner, &text);
            }
        });
    });
}

#[cfg(not(windows))]
fn take_clipboard(_app: &AppHandle, _id: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_shared_open_text_is_taken() {
        assert!(takes(true, false, 3));
        assert!(!takes(false, false, 3), "sharing is off");
        assert!(!takes(true, true, 3), "a password");
        assert!(!takes(true, false, 0), "nothing on it");
    }

    #[test]
    fn an_old_image_or_runtime_has_no_cameras_to_choose() {
        assert!(lacks_cameras("not_supported") && lacks_cameras("method_not_found"));
        assert!(!lacks_cameras("guest_unavailable"));
    }

    #[test]
    fn a_window_is_subscribed_read_and_dropped() {
        let watched = Watched::default();
        watched.watch("a");
        assert_eq!(watched.take_pending(), [("a".to_string(), true)]);
        assert!(watched.take_pending().is_empty());
        assert!(watched.turn("a", 3) && !watched.turn("b", 1));
        assert_eq!((watched.turns("a"), watched.turns("b")), (3, 0));
        watched.ask_again();
        assert_eq!(watched.take_pending(), [("a".to_string(), true)]);
        watched.forget("a");
        assert_eq!(watched.take_pending(), [("a".to_string(), false)]);
        assert_eq!(turns_of(&json!({ "turns": 1 })), 1);
        assert_eq!(turns_of(&json!({})), 0, "an older runtime");
    }
}
