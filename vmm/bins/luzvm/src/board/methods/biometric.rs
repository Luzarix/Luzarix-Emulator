// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `biometric.*` (LVMP 1.12, ADR 0037): the fingerprint reader, through luzarix-agent.

use std::sync::Arc;

use luz_agent::{Agent, CALL_TIMEOUT};
use luz_control::protocol::types::biometric::BiometricTouchParams;
use luz_control::protocol::types::common::Empty;
use luz_control::server::MethodTable;
use serde_json::json;

use super::super::parts::Parts;
use super::{agent_error, invalid};

pub fn add(table: &mut MethodTable, parts: &Arc<Parts>) {
    let device = parts.clone();
    table.add_plain("biometric.status", move || {
        let answer = device
            .agent
            .call("fingerprint.status", json!({}), CALL_TIMEOUT);
        answer.map_err(agent_error)
    });
    let device = parts.clone();
    table.add_params("biometric.touch", move |params: BiometricTouchParams| {
        if !(1..=10).contains(&params.finger) {
            return Err(invalid("finger: 1 to 10"));
        }
        let finger = json!({"finger": params.finger});
        let answer = device.agent.call("fingerprint.touch", finger, CALL_TIMEOUT);
        answer.map(|_| Empty {}).map_err(agent_error)
    });
}
