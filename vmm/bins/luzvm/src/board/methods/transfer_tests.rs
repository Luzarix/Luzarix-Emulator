// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One transfer of a kind at a time, its cancel, and the errors of the contract.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use luz_agent::transfer::TransferError;
use luz_agent::{AgentError, AgentErrorKind};
use luz_control::protocol::ErrorKind;

use super::{Transfers, Work, refusal};

#[test]
fn one_installation_and_one_copy_run_at_a_time() {
    let transfers = Arc::new(Transfers::default());
    let Ok(first) = transfers.take(Work::Install, Some("a".into())) else {
        panic!("free");
    };
    let busy = |work, request: Option<&str>| {
        let taken = transfers.take(work, request.map(String::from));
        taken.err().map(|error| error.data.kind)
    };
    assert_eq!(busy(Work::Install, None), Some(ErrorKind::Busy));
    assert_eq!(busy(Work::Copy, Some("a")), Some(ErrorKind::Busy));
    let Ok(copy) = transfers.take(Work::Copy, None) else {
        panic!("free");
    };
    assert!(transfers.cancel("a").is_ok());
    assert!(first.cancelled.load(Ordering::Acquire));
    assert!(!copy.cancelled.load(Ordering::Acquire));
    drop(first);
    let gone = transfers.cancel("a").err().map(|error| error.data.kind);
    assert_eq!(gone, Some(ErrorKind::NotFound));
    assert_eq!(busy(Work::Install, None), None);
}

#[test]
fn the_agents_answers_become_the_contracts_errors() {
    let of = |kind: &str| {
        let error = AgentError::new(AgentErrorKind::from_wire(kind), "why");
        let object = refusal(TransferError::Agent(error));
        (object.data.kind, object.data.detail, object.message)
    };
    let refused = of("refused");
    assert_eq!(refused.0, ErrorKind::VmState);
    assert_eq!(
        (refused.1.as_deref(), refused.2.as_str()),
        (Some("refused"), "why")
    );
    let old = of("not_supported");
    assert_eq!(old.1.as_deref(), Some("old_image"));
    let absent = refusal(TransferError::Agent(AgentError::absent()));
    assert_eq!(absent.data.kind, ErrorKind::NotSupported);
    assert_eq!(absent.data.detail.as_deref(), Some("no_agent"));
    assert_eq!(of("no_space").0, ErrorKind::Resource);
    assert_eq!(of("guest_unavailable").0, ErrorKind::GuestUnavailable);
    assert_eq!(of("busy").0, ErrorKind::Busy);
    let cancelled = refusal(TransferError::Cancelled);
    assert_eq!(cancelled.data.detail.as_deref(), Some("cancelled"));
}
