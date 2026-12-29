// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Devices that name a proxy of the list: which they are, whether their configuration can be used, and the address they
//! start with. None of it ends in a direct connection nobody asked for.

use std::collections::HashMap;
use std::sync::MutexGuard;

use luz_api::protocol::{ErrorKind, Event};
use luz_api::types::proxies::ProxyCheck;
use luz_config::config::DeviceConfig;
use luz_config::network::NetworkConfig;
use luz_library::records::DeviceRecord;

use super::super::Context;
use crate::service::{Failure, Service, fail};

const MEMBER: &str = "config.network.proxy_id";

fn proxy_id(config: &DeviceConfig) -> Option<&str> {
    let id = config.network.as_ref().and_then(NetworkConfig::proxy_id);
    id.map(|id| id.0.as_str())
}

/// The devices whose configuration names the proxy.
pub(super) fn users(service: &Service, proxy: &str) -> Vec<DeviceRecord> {
    let mut records = service.records();
    records.retain(|record| proxy_id(&record.config) == Some(proxy));
    records
}

/// Ids of the devices by the proxy they name.
pub(super) fn by_proxy(service: &Service) -> HashMap<String, Vec<String>> {
    let mut named: HashMap<String, Vec<String>> = HashMap::new();
    for record in service.records() {
        if let Some(proxy) = proxy_id(&record.config) {
            named.entry(proxy.into()).or_default().push(record.id);
        }
    }
    named
}

/// A configuration has an address of its own or names a proxy that is in the list.
pub(in crate::methods) fn check_named(ctx: &Context, config: &DeviceConfig) -> Result<(), Failure> {
    let Some(id) = proxy_id(config) else {
        return Ok(());
    };
    if config.network.as_ref().is_some_and(|n| n.proxy().is_some()) {
        let message = "`proxy` and `proxy_id` are two proxies: leave one out";
        return Err(fail(ErrorKind::InvalidParams, message).with_detail(MEMBER));
    }
    let found = ctx.service.proxies.list.get(id);
    found.map(|_| ()).map_err(|failure| at_member(&failure))
}

/// `failure` about the configuration's member.
fn at_member(failure: &Failure) -> Failure {
    // The path of a list that cannot be read is worth more than the member's name.
    let why = match (&failure.data.detail, failure.data.kind) {
        (Some(path), ErrorKind::Resource) => format!("{} ({path})", failure.message),
        _ => failure.message.clone(),
    };
    fail(failure.data.kind, why).with_detail(MEMBER)
}

/// The proxy of the list a device starts with, as `Launch` takes it. The list does not change until it is dropped.
#[derive(Default)]
pub(in crate::methods) struct ForStart<'a> {
    /// Its address now, whatever it was at the last start.
    pub address: Option<String>,
    /// What its last check found.
    pub exit: Option<ProxyCheck>,
    _applying: Option<MutexGuard<'a, ()>>,
}

pub(in crate::methods) fn for_start<'a>(
    ctx: &'a Context,
    config: &DeviceConfig,
) -> Result<ForStart<'a>, Failure> {
    let Some(id) = proxy_id(config) else {
        return Ok(ForStart::default());
    };
    let applying = ctx.service.proxies.applying();
    let entry = ctx.service.proxies.list.get(id);
    let found = entry.and_then(|entry| Ok((entry.address()?, entry.info(Vec::new()).last_check)));
    let (address, exit) = found.map_err(|failure| at_member(&failure))?;
    Ok(ForStart {
        address: Some(address.url()),
        exit,
        _applying: Some(applying),
    })
}

/// Whether two configurations are the same but for the proxy (and the version of `luz-config` that knows it).
pub(in crate::methods) fn alone_differs(kept: &DeviceConfig, wanted: &DeviceConfig) -> bool {
    let without = |config: &DeviceConfig| {
        let mut config = config.clone();
        config.luz_config = String::new();
        let network = config.network.get_or_insert(NetworkConfig::Wifi {
            proxy: None,
            proxy_id: None,
        });
        forget(network);
        config
    };
    without(kept) == without(wanted)
}

fn forget(network: &mut NetworkConfig) {
    if let NetworkConfig::Wifi { proxy, proxy_id }
    | NetworkConfig::Mobile {
        proxy, proxy_id, ..
    } = network
    {
        (*proxy, *proxy_id) = (None, None);
    }
}

/// Takes the proxy out of the configurations of `devices`, then does `delete`; when either fails they are as they were.
pub(super) fn detach(
    ctx: &Context,
    devices: &[DeviceRecord],
    delete: impl FnOnce() -> Result<(), Failure>,
) -> Result<(), Failure> {
    let mut detached = Vec::with_capacity(devices.len());
    let mut done = Ok(());
    for record in devices {
        let mut without = record.clone();
        without.config.network.iter_mut().for_each(forget);
        done = ctx.service.put(without.clone());
        if done.is_err() {
            break;
        }
        detached.push(without);
    }
    if let Err(failure) = done.and_then(|()| delete()) {
        for record in &devices[..detached.len()] {
            // What cannot be written now stays without the proxy; the failure says that something went wrong.
            let _ = ctx.service.put(record.clone());
        }
        return Err(failure);
    }
    for record in &detached {
        let info = ctx.service.info(record);
        ctx.service.hub.broadcast(Event::DeviceUpdated(info));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(network: &str) -> DeviceConfig {
        let text = format!(
            r#"{{"luz_config":"1.4","profile":"testing","image":{{"id":"img"}}{network}}}"#
        );
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn only_the_proxy_changes_while_a_device_runs() {
        let id = r#""proxy_id":"6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35""#;
        let wifi = |more: &str| config(&format!(r#","network":{{"mode":"wifi"{more}}}"#));
        let direct = config("");
        let listed = wifi(&format!(",{id}"));
        assert!(alone_differs(&direct, &listed) && alone_differs(&listed, &direct));
        assert!(alone_differs(&wifi(r#","proxy":"http://h:1""#), &listed));
        let mut older = direct.clone();
        older.luz_config = "1.1".into();
        assert!(
            alone_differs(&older, &listed),
            "a proxy of the list needs 1.4"
        );
        let mobile = config(&format!(
            r#","network":{{"mode":"mobile","country":"DE",{id}}}"#
        ));
        assert!(!alone_differs(&listed, &mobile));
        assert!(!alone_differs(
            &listed,
            &config(r#","network":{"mode":"none"}"#)
        ));
        let mut root = listed.clone();
        root.root = Some(false);
        assert!(!alone_differs(&listed, &root));
    }
}
