// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `access.*` (1.9, ADR 0031, ADR 0044): the tokens of clients over the network. `remote` refuses all of it to those clients.

use luz_api::protocol::ErrorKind;
use luz_api::types::access::{AccessList, NetworkAccess, NetworkChoice, TokenAdded, TokenRequest};

use super::Context;
use crate::network;
use crate::service::{Failure, fail};

pub(super) fn list(ctx: &Context) -> AccessList {
    AccessList {
        network: ctx.service.network.state(),
        tokens: ctx.service.tokens.list(),
    }
}

/// The devices are named by their ids: a name can be given to another device later.
pub(super) fn add(ctx: &Context, asked: &TokenRequest) -> Result<TokenAdded, Failure> {
    let records = ctx.service.records();
    for id in asked.devices.iter().flatten() {
        if !records.iter().any(|record| record.id == *id) {
            let failure = fail(ErrorKind::NotFound, format!("no device with the id `{id}`"));
            return Err(failure.with_detail("devices"));
        }
    }
    ctx.service.tokens.add(asked)
}

pub(super) fn remove(ctx: &Context, name: &str) -> Result<(), Failure> {
    ctx.service.tokens.remove(name)
}

pub(super) fn set_network(ctx: &Context, choice: &NetworkChoice) -> Result<NetworkAccess, Failure> {
    network::change(ctx.service, choice)
}
