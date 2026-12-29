// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Another proxy for devices that run (LVMP `net.proxy.set`): all of them take it, or none keeps it.

use std::time::Duration;

use luz_api::protocol::ErrorKind;
use luz_config::config::DeviceConfig;
use luz_config::network::NetworkConfig;
use luz_control::protocol::types::net::ProxyParams;
use luz_library::proxies::{Entry, ProxyAddress};
use luz_library::records::DeviceRecord;

use super::super::Context;
use super::super::other::lvmp_failure;
use super::named;
use crate::service::{Failure, fail};

/// `luz-net` answers at once; the runtime gives it 10 s.
const TIMEOUT: Duration = Duration::from_secs(15);

pub(super) fn runs(ctx: &Context, record: &DeviceRecord) -> bool {
    !ctx.service.supervisor.live(&record.id).is_stopped()
}

/// Devices that took another proxy, with what they had before.
pub(in crate::methods) struct Told {
    devices: Vec<DeviceRecord>,
    /// `Err`: an address that cannot be opened here; nobody can be given it again.
    before: Result<Option<ProxyAddress>, Failure>,
}

impl Told {
    /// Gives the devices what they had: the change could not be kept.
    pub(in crate::methods) fn take_back(self, ctx: &Context) {
        if let Ok(before) = self.before {
            for record in &self.devices {
                // A device that ended meanwhile starts with what is kept.
                let _ = set(ctx, record, before.as_ref());
            }
        }
    }
}

fn set(ctx: &Context, record: &DeviceRecord, proxy: Option<&ProxyAddress>) -> Result<(), Failure> {
    let params = serde_json::to_value(ProxyParams {
        upstream: proxy.map(ProxyAddress::upstream),
    })
    .map_err(|e| fail(ErrorKind::InternalError, e.to_string()))?;
    let supervisor = &ctx.service.supervisor;
    let answer = supervisor.call(&record.id, "net.proxy.set", Some(params), None, TIMEOUT);
    answer.map(|_| ()).map_err(|error| {
        let refused = lvmp_failure(error);
        let name = &record.name;
        let message = format!(
            "device `{name}` runs and did not take the proxy, so nothing was changed: {}",
            refused.message
        );
        fail(refused.data.kind, message).with_detail(&record.id)
    })
}

fn tell(
    ctx: &Context,
    devices: Vec<DeviceRecord>,
    next: Option<&ProxyAddress>,
    before: Result<Option<ProxyAddress>, Failure>,
) -> Result<Told, Failure> {
    let mut told = Told {
        devices: Vec::with_capacity(devices.len()),
        before,
    };
    for record in devices {
        if let Err(failure) = set(ctx, &record, next) {
            // It may have taken it although no answer came.
            told.devices.push(record);
            told.take_back(ctx);
            return Err(failure);
        }
        told.devices.push(record);
    }
    Ok(told)
}

/// Gives the running devices that name `kept` the address of `next`.
pub(super) fn tell_users(ctx: &Context, kept: &Entry, next: &Entry) -> Result<Told, Failure> {
    let mut devices = named::users(ctx.service, kept.id());
    devices.retain(|record| runs(ctx, record));
    let address = if devices.is_empty() {
        None
    } else {
        Some(next.address()?)
    };
    tell(ctx, devices, address.as_ref(), kept.address().map(Some))
}

/// The proxy a configuration leads through; `None`: a direct connection.
fn address_of(ctx: &Context, config: &DeviceConfig) -> Result<Option<ProxyAddress>, Failure> {
    let network = config.network.as_ref();
    if let Some(id) = network.and_then(NetworkConfig::proxy_id) {
        return ctx.service.proxies.list.get(&id.0)?.address().map(Some);
    }
    let own = network.and_then(NetworkConfig::proxy);
    let address = own.map(ProxyAddress::from_url).transpose();
    address.map_err(|why| fail(ErrorKind::InvalidParams, why).with_detail("config.network.proxy"))
}

/// `devices.update` of `record` with `config`, which differs in the proxy alone when the device runs: it goes over to the
/// proxy at once. `None`: nothing to tell, or nobody.
pub(in crate::methods) fn switch(
    ctx: &Context,
    record: &DeviceRecord,
    config: &DeviceConfig,
) -> Result<Option<Told>, Failure> {
    let proxies = |config: &DeviceConfig| {
        let network = config.network.as_ref();
        let own = network.and_then(NetworkConfig::proxy).cloned();
        (own, network.and_then(NetworkConfig::proxy_id).cloned())
    };
    if !runs(ctx, record) || proxies(&record.config) == proxies(config) {
        return Ok(None);
    }
    let _applying = ctx.service.proxies.applying();
    let next = address_of(ctx, config)?;
    let before = address_of(ctx, &record.config);
    tell(ctx, vec![record.clone()], next.as_ref(), before).map(Some)
}
