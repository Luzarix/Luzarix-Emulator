// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The screen's UI tree (ADR 0005). The guest starts its tree server at the first question and answers `unavailable`
//! when it is not up within ten seconds, which a busy computer needs. The server goes on starting meanwhile, so the
//! question is put again; other calls to the agent get their turn in between.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::client::Agent;
use crate::error::{AgentError, AgentErrorKind};

/// How long a server that is still starting is asked again; with [`CALL_TIMEOUT`] less than a client waits.
pub const START_LIMIT: Duration = Duration::from_secs(25);
pub const PAUSE: Duration = Duration::from_millis(250);
/// A walk over a full screen of a busy guest.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// `ui.tree` with the params as they are.
pub fn read(
    agent: &dyn Agent,
    params: &Value,
    start_limit: Duration,
    pause: Duration,
) -> Result<Value, AgentError> {
    let began = Instant::now();
    loop {
        match agent.call("ui.tree", params.clone(), CALL_TIMEOUT) {
            Err(error)
                if error.kind == AgentErrorKind::Unavailable && began.elapsed() < start_limit =>
            {
                thread::sleep(pause);
            }
            answer => return answer,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    use serde_json::json;

    use super::*;
    use crate::testing::{FakeAgent, refused};

    /// Asks a guest whose first `failures` answers are of `kind`: the result and how often it was asked.
    fn ask(failures: u32, kind: &'static str, limit: Duration) -> (Result<Value, AgentError>, u32) {
        let asked = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&asked);
        let agent = FakeAgent::new(move |method, params| {
            assert_eq!((method, params), ("ui.tree", &json!({"windows": true})));
            if count.fetch_add(1, Ordering::SeqCst) < failures {
                return Err(refused(kind));
            }
            Ok(json!({"xml": "<hierarchy/>"}))
        });
        let answer = read(&*agent, &json!({"windows": true}), limit, Duration::ZERO);
        (answer, asked.load(Ordering::SeqCst))
    }

    #[test]
    fn a_server_that_is_still_starting_is_asked_again() {
        let (answer, asked) = ask(2, "unavailable", START_LIMIT);
        assert_eq!(answer.unwrap()["xml"], "<hierarchy/>");
        assert_eq!(asked, 3);
    }

    #[test]
    fn the_last_refusal_is_given_after_the_limit() {
        let (answer, asked) = ask(u32::MAX, "unavailable", Duration::ZERO);
        assert_eq!(answer.unwrap_err().kind, AgentErrorKind::Unavailable);
        assert_eq!(asked, 1);
    }

    #[test]
    fn other_errors_are_given_at_once() {
        for kind in ["guest_unavailable", "internal_error", "invalid_params"] {
            let (answer, asked) = ask(1, kind, START_LIMIT);
            assert_eq!(answer.unwrap_err().kind.as_str(), kind);
            assert_eq!(asked, 1);
        }
    }
}
