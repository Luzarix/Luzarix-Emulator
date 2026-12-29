// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Answers of the last 256 request ids for 10 minutes: a retry with the same `request_id` gets the stored
//! answer instead of running the method again (`docs/api.md`, "Envelope").

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use luz_api::protocol::Outcome;

const CAPACITY: usize = 256;
const LIFETIME: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct RequestCache {
    entries: Mutex<VecDeque<(String, Instant, Outcome)>>,
}

impl RequestCache {
    /// The stored answer to `request_id`, while it is fresh.
    pub fn get(&self, request_id: &str) -> Option<Outcome> {
        let entries = self.entries.lock().ok()?;
        entries
            .iter()
            .find(|(id, at, _)| id == request_id && at.elapsed() < LIFETIME)
            .map(|(_, _, outcome)| outcome.clone())
    }

    pub fn put(&self, request_id: &str, outcome: &Outcome) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        entries.retain(|(id, at, _)| id != request_id && at.elapsed() < LIFETIME);
        if entries.len() >= CAPACITY {
            entries.pop_front();
        }
        entries.push_back((request_id.into(), Instant::now(), outcome.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_the_last_answers() {
        let cache = RequestCache::default();
        for n in 0..300 {
            cache.put(&format!("r{n}"), &Outcome::Result(json!(n)));
        }
        assert_eq!(cache.get("r299"), Some(Outcome::Result(json!(299))));
        assert_eq!(cache.get("r0"), None);
    }
}
