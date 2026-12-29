// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The control thread of a running device: one LVMP connection that carries input and actions.
//! Commands come from the screen window and the toolbar through a channel and never block them;
//! touch moves that pile up are merged (only the newest position of a pointer is sent).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lvmp::{Client, LvmpError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TouchAction {
    Down,
    Move,
    Up,
}

/// One contact change in device pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TouchEvent {
    pub pointer: u8,
    pub action: TouchAction,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone)]
pub enum ControlCommand {
    Touch(TouchEvent),
    /// A key of the board keyboard map (`KEY_BACK`, `KEY_HOMEPAGE`, …), pressed and released.
    Key(String),
    Text(String),
    /// The whole state of the gamepad, the params of `input.gamepad`.
    Gamepad(Value),
    /// Ctrl+V: the computer's text becomes the device's clipboard (when that is shared) and is typed.
    Paste(String),
    /// A wheel turn at a device point: a short swipe by `dx`, `dy` panel pixels.
    Scroll { x: i32, y: i32, dx: i32, dy: i32 },
    Shutdown { timeout_ms: u64 },
}

/// How the window shows a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Info,
    Error,
}

/// Called with a message the user should see (an action the device refused, a text that was only copied).
pub type Notice = Box<dyn Fn(String, Tone) + Send>;

const COPIED: &str = "Copied to the device's clipboard";

/// Starts the control thread on `client`; the thread ends when every sender is dropped.
pub fn start(client: Client, notice: Notice, share: Arc<AtomicBool>) -> Sender<ControlCommand> {
    let (sender, receiver) = channel();
    thread::Builder::new()
        .name("device-control".into())
        .spawn(move || run(client, receiver, notice, &share))
        .ok();
    sender
}

const SCROLL_POINTER: u8 = 9;
const SCROLL_STEPS: i32 = 6;
const SCROLL_STEP: Duration = Duration::from_millis(8);

fn run(mut client: Client, receiver: Receiver<ControlCommand>, notice: Notice, share: &AtomicBool) {
    let mut last_notice = Instant::now() - Duration::from_secs(60);
    while let Ok(first) = receiver.recv() {
        let mut batch = vec![first];
        batch.extend(receiver.try_iter());
        for request in requests(batch) {
            let result = match request {
                Request::Call(method, params) => client.call(method, params).map(|_| ()),
                Request::Scroll { x, y, dx, dy } => scroll(&mut client, (x, y), (dx, dy)),
                Request::Paste(text) => paste(&mut client, &text, share.load(Ordering::Relaxed), &notice),
            };
            if let Err(error) = result {
                if error.kind == "transport" {
                    return;
                }
                if last_notice.elapsed() > Duration::from_secs(3) {
                    last_notice = Instant::now();
                    notice(message(&error), Tone::Error);
                }
            }
        }
    }
}

enum Request {
    Call(&'static str, Value),
    Scroll { x: i32, y: i32, dx: i32, dy: i32 },
    Paste(String),
}

/// Turns a batch of commands into LVMP calls: runs of touch events become one `input.touch` call in
/// which a move is kept only when no later move of the same pointer follows before its next down / up.
fn requests(batch: Vec<ControlCommand>) -> Vec<Request> {
    let mut out = Vec::new();
    let mut touches: Vec<TouchEvent> = Vec::new();
    let flush = |touches: &mut Vec<TouchEvent>, out: &mut Vec<Request>| {
        if !touches.is_empty() {
            out.push(Request::Call("input.touch", json!({ "events": merged(touches) })));
            touches.clear();
        }
    };
    for command in batch {
        match command {
            ControlCommand::Touch(event) => touches.push(event),
            other => {
                flush(&mut touches, &mut out);
                out.push(match other {
                    ControlCommand::Key(key) => Request::Call("input.key", json!({ "key": key, "action": "press" })),
                    ControlCommand::Text(text) => Request::Call("input.text", json!({ "text": text })),
                    ControlCommand::Paste(text) => Request::Paste(text),
                    ControlCommand::Gamepad(state) => Request::Call("input.gamepad", state),
                    ControlCommand::Scroll { x, y, dx, dy } => Request::Scroll { x, y, dx, dy },
                    ControlCommand::Shutdown { timeout_ms } => {
                        Request::Call("vm.shutdown", json!({ "timeout_ms": timeout_ms }))
                    }
                    ControlCommand::Touch(_) => continue,
                });
            }
        }
    }
    flush(&mut touches, &mut out);
    out
}

fn merged(events: &[TouchEvent]) -> Vec<TouchEvent> {
    let mut kept: Vec<TouchEvent> = Vec::with_capacity(events.len());
    for event in events {
        if event.action == TouchAction::Move
            && let Some(last) = kept.last_mut()
            && last.action == TouchAction::Move
            && last.pointer == event.pointer
        {
            *last = *event;
            continue;
        }
        kept.push(*event);
    }
    kept
}

/// The text goes to the device's clipboard first, so its apps can paste it too; then it is typed. With no field
/// in focus the clipboard is all that happens, and the user is told. An image or runtime without a clipboard only types.
fn paste(client: &mut Client, text: &str, share: bool, notice: &Notice) -> Result<(), LvmpError> {
    let copied = share && client.call("agent.clipboard.set", json!({ "text": text })).is_ok();
    match client.call("input.text", json!({ "text": text })) {
        Err(error) if copied && error.kind == "vm_state" => {
            notice(COPIED.into(), Tone::Info);
            Ok(())
        }
        typed => typed.map(|_| ()),
    }
}

fn scroll(client: &mut Client, (x, y): (i32, i32), (dx, dy): (i32, i32)) -> Result<(), LvmpError> {
    let touch = |client: &mut Client, action: &str, step: i32| {
        let (x, y) = (x + dx * step / SCROLL_STEPS, y + dy * step / SCROLL_STEPS);
        client.call("input.touch", json!({ "events": [{ "pointer": SCROLL_POINTER, "action": action, "x": x, "y": y }] }))
    };
    touch(client, "down", 0)?;
    for step in 1..=SCROLL_STEPS {
        thread::sleep(SCROLL_STEP);
        touch(client, "move", step)?;
    }
    touch(client, "up", SCROLL_STEPS)?;
    Ok(())
}

fn message(error: &LvmpError) -> String {
    match error.kind.as_str() {
        "not_supported" if error.message.contains("agent text path") => {
            "Only Latin letters, digits and symbols can be typed for now".into()
        }
        "guest_unavailable" => "Android is not ready yet".into(),
        _ => error.message.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(pointer: u8, action: TouchAction, x: i32) -> ControlCommand {
        ControlCommand::Touch(TouchEvent { pointer, action, x, y: 0 })
    }

    #[test]
    fn piled_up_moves_are_merged() {
        let batch = vec![
            touch(0, TouchAction::Down, 1),
            touch(0, TouchAction::Move, 2),
            touch(0, TouchAction::Move, 3),
            touch(0, TouchAction::Move, 4),
            touch(0, TouchAction::Up, 4),
            ControlCommand::Key("KEY_BACK".into()),
            touch(0, TouchAction::Move, 9),
        ];
        let calls = requests(batch);
        assert_eq!(calls.len(), 3);
        let Request::Call(method, params) = &calls[0] else { panic!("call") };
        assert_eq!(*method, "input.touch");
        let xs: Vec<i64> = params["events"].as_array().expect("events").iter().map(|e| e["x"].as_i64().unwrap_or(0)).collect();
        assert_eq!(xs, [1, 4, 4]);
        assert!(matches!(&calls[1], Request::Call("input.key", _)));
    }
}
