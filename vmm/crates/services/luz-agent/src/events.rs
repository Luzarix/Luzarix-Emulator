// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the device's window follows (ADR 0035): how Android turned the picture, and that an app copied something. The
//! agent answers `events.next` when the next change happens, so nothing polls the guest.

use std::time::Duration;

use serde_json::{Value, json};

use crate::client::Agent;
use crate::error::AgentErrorKind;
use crate::signal::Signal;

/// How long the agent holds a call without a change, and how long the host waits for that answer.
const HOLD_MS: u64 = 30_000;
const ANSWER: Duration = Duration::from_secs(45);
/// Before the next attempt when the guest did not answer.
const PAUSE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Quarter turns of the picture (0-3).
    Turned(u8),
    /// The device's clipboard has a new text of so many characters.
    Copied { characters: u32, sensitive: bool },
}

/// What the host knows of the guest's state.
#[derive(Default)]
struct Known {
    seq: u64,
    turns: Option<u64>,
    copied: u64,
}

impl Known {
    /// The changes an answer brings.
    fn take(&mut self, answer: &Value) -> Vec<Change> {
        let number = |value: &Value, name: &str| value.get(name).and_then(Value::as_u64);
        let mut changes = Vec::new();
        let seq = number(answer, "seq").unwrap_or(0);
        // The agent started again, or the device went back to a snapshot: its counts start over.
        let again = seq < self.seq;
        self.seq = seq;
        if let Some(turns) =
            number(answer, "rotation").filter(|_| self.turns != number(answer, "rotation"))
        {
            self.turns = Some(turns);
            changes.extend(u8::try_from(turns).ok().map(Change::Turned));
        }
        let clipboard = answer.get("clipboard").unwrap_or(&Value::Null);
        let copied = number(clipboard, "seq").unwrap_or(0);
        if copied > self.copied && !again {
            changes.push(Change::Copied {
                characters: number(clipboard, "characters")
                    .and_then(|count| u32::try_from(count).ok())
                    .unwrap_or(u32::MAX),
                sensitive: clipboard.get("sensitive").and_then(Value::as_bool) != Some(false),
            });
        }
        self.copied = copied;
        changes
    }
}

/// Tells every change until `stopping`; `agent` is a session of its own ([`crate::EVENTS_PORT`]).
pub fn follow(agent: &dyn Agent, stopping: &Signal, tell: &dyn Fn(Change)) {
    let mut known = Known::default();
    while !stopping.is_set() {
        let params = json!({"after": known.seq, "wait_ms": HOLD_MS});
        match agent.call("events.next", params, ANSWER) {
            Ok(answer) => known.take(&answer).into_iter().for_each(tell),
            Err(error) if error.kind == AgentErrorKind::NotSupported => return,
            Err(_) => {
                stopping.wait(PAUSE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::testing::{FakeAgent, refused};

    fn copied(characters: u32, sensitive: bool) -> Change {
        Change::Copied {
            characters,
            sensitive,
        }
    }

    #[test]
    fn every_change_is_told_once() {
        let mut known = Known::default();
        let boot = json!({"seq": 0, "rotation": null, "clipboard": null});
        assert_eq!(known.take(&boot), []);
        let turned = json!({"seq": 1, "rotation": 1, "clipboard": null});
        assert_eq!(known.take(&turned), [Change::Turned(1)]);
        assert_eq!(known.take(&turned), []);
        let text = json!({"seq": 2, "rotation": 1,
            "clipboard": {"seq": 2, "characters": 5, "sensitive": false}});
        assert_eq!(known.take(&text), [copied(5, false)]);
        let both = json!({"seq": 4, "rotation": 0,
            "clipboard": {"seq": 3, "characters": 9, "sensitive": true}});
        assert_eq!(known.take(&both), [Change::Turned(0), copied(9, true)]);
    }

    #[test]
    fn an_agent_that_started_again_brings_no_old_text() {
        let mut known = Known::default();
        let clipboard = |seq: u64| json!({"seq": seq, "characters": 1, "sensitive": false});
        known.take(&json!({"seq": 8, "rotation": 1, "clipboard": clipboard(8)}));
        let earlier = json!({"seq": 3, "rotation": 1, "clipboard": clipboard(2)});
        assert_eq!(known.take(&earlier), []);
        let next = json!({"seq": 4, "rotation": 1, "clipboard": clipboard(4)});
        assert_eq!(known.take(&next), [copied(1, false)]);
    }

    #[test]
    fn the_loop_asks_after_the_last_change_and_ends_with_an_older_agent() {
        let agent = FakeAgent::new(|_, params| match params["after"].as_u64() {
            Some(0) => Ok(json!({"seq": 6, "rotation": 3, "clipboard": null})),
            _ => Err(refused("not_supported")),
        });
        let told = Mutex::new(Vec::new());
        follow(agent.as_ref(), &Signal::new(), &|change| {
            told.lock().unwrap().push(change);
        });
        assert_eq!(*told.lock().unwrap(), [Change::Turned(3)]);
        let calls = agent.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].1["after"], 6);
    }
}
