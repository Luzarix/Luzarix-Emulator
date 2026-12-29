// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Telling the changed issues, and what the watch for a frozen device (ADR 0046) takes from and gives to the health
//! watcher.

use std::sync::atomic::Ordering;

use serde_json::json;

use super::{Changed, HealthWatcher, lock};
use crate::values::now_ms;

impl HealthWatcher {
    /// How often the agent answered the watcher; it grows while the agent is there.
    pub fn answers(&self) -> u64 {
        self.answers.load(Ordering::SeqCst)
    }

    /// The image's agent has no `health.read`, so it is not asked and its silence means nothing.
    pub fn agent_unasked(&self) -> bool {
        self.agent_off.load(Ordering::SeqCst)
    }

    /// An issue that another watch of the runtime found.
    pub fn raise(&self, kind: &str, process: &str, reason: &str) {
        let mut changed = Changed::new();
        self.count(kind, process, reason, now_ms(), 1, &mut changed);
        self.announce(changed);
    }

    pub(super) fn announce(&self, changed: Changed) {
        for (kind, process) in changed {
            let Some(issue) = lock(&self.issues).get(&kind, &process).cloned() else {
                continue;
            };
            let reason = issue.reason.as_deref().unwrap_or("");
            let line = format!(
                "health: {} {} x{} {reason}",
                issue.kind, issue.process, issue.count
            );
            (self.log)(line.trim());
            (self.notify)(json!(issue));
        }
    }
}
