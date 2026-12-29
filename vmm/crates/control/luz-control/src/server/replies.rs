// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The request-id cache (`docs/lvmp.md`, "Envelope"): the outcomes of the last 256 request ids for 10 minutes,
//! so that a retry of an operation is answered once and not run again.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::protocol::Outcome;

/// Request ids kept.
pub const REPLY_LIMIT: usize = 256;

/// How long an outcome is kept.
pub const REPLY_TTL: Duration = Duration::from_secs(10 * 60);

/// Outcomes by request id, oldest first.
pub(crate) struct ReplyCache {
    limit: usize,
    ttl: Duration,
    entries: VecDeque<(String, Instant, Outcome)>,
}

impl ReplyCache {
    pub(crate) fn new(limit: usize, ttl: Duration) -> ReplyCache {
        ReplyCache {
            limit,
            ttl,
            entries: VecDeque::new(),
        }
    }

    /// The stored outcome of `request_id`, when it is younger than the time to live at `now`.
    pub(crate) fn get(&mut self, request_id: &str, now: Instant) -> Option<Outcome> {
        self.expire(now);
        self.entries
            .iter()
            .find(|(id, _, _)| id == request_id)
            .map(|(_, _, outcome)| outcome.clone())
    }

    /// Keeps `outcome` of `request_id`, dropping the oldest entries beyond the limit.
    pub(crate) fn put(&mut self, request_id: &str, outcome: Outcome, now: Instant) {
        self.entries.retain(|(id, _, _)| id != request_id);
        self.entries
            .push_back((request_id.to_string(), now, outcome));
        while self.entries.len() > self.limit {
            self.entries.pop_front();
        }
        self.expire(now);
    }

    fn expire(&mut self, now: Instant) {
        while self
            .entries
            .front()
            .is_some_and(|(_, at, _)| now.saturating_duration_since(*at) > self.ttl)
        {
            self.entries.pop_front();
        }
    }
}

/// Whether an outcome is kept: a retryable error (`busy`, `timeout`, `guest_unavailable`) is not, so that the retry
/// of the same request id runs the method again.
pub(crate) fn keeps(outcome: &Outcome) -> bool {
    match outcome {
        Outcome::Result(_) => true,
        Outcome::Error(error) => !error.data.retryable,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn keeps_the_last_ids_for_the_time_to_live() {
        let start = Instant::now();
        let mut cache = ReplyCache::new(2, Duration::from_secs(10));
        cache.put("a", Outcome::Result(json!(1)), start);
        cache.put("b", Outcome::Result(json!(2)), start);
        cache.put(
            "c",
            Outcome::Result(json!(3)),
            start + Duration::from_secs(1),
        );
        assert_eq!(cache.get("a", start), None, "beyond the limit");
        assert_eq!(cache.get("b", start), Some(Outcome::Result(json!(2))));
        let late = start + Duration::from_secs(11);
        assert_eq!(cache.get("b", late), None, "expired");
        assert_eq!(cache.get("c", late), Some(Outcome::Result(json!(3))));
    }

    #[test]
    fn a_repeated_id_replaces_its_outcome() {
        let now = Instant::now();
        let mut cache = ReplyCache::new(REPLY_LIMIT, REPLY_TTL);
        cache.put("a", Outcome::Result(json!(1)), now);
        cache.put("a", Outcome::Result(json!(2)), now);
        assert_eq!(cache.get("a", now), Some(Outcome::Result(json!(2))));
        assert_eq!(cache.entries.len(), 1);
    }
}
