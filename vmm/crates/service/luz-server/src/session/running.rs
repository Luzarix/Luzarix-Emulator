// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The calls of one client that run at once.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A running call of a client, counted until it is dropped.
pub(super) struct Running(Arc<AtomicUsize>);

impl Running {
    /// Counts one more; `None` when `limit` of them run.
    pub(super) fn begin(calls: &Arc<AtomicUsize>, limit: Option<usize>) -> Option<Running> {
        let running = Running(calls.clone());
        let before = calls.fetch_add(1, Ordering::SeqCst);
        limit.is_none_or(|limit| before < limit).then_some(running)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_of_a_network_client_are_bounded() {
        let calls = Arc::default();
        let mut held: Vec<Option<Running>> =
            (0..3).map(|_| Running::begin(&calls, Some(2))).collect();
        assert!(held[1].is_some() && held[2].is_none());
        assert!(
            Running::begin(&calls, None).is_some(),
            "the pipe has no limit"
        );
        held.remove(0);
        assert!(Running::begin(&calls, Some(2)).is_some());
        drop(held);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
