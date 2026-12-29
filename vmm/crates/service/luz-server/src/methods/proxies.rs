// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `proxies.*` (1.9, ADR 0049): the list of proxies devices can use.

mod check;
mod named;
mod running;

use luz_api::protocol::{Call, ErrorKind, Event};
use luz_api::types::common::Empty;
use luz_api::types::proxies::{
    AddProxyParams, DeleteProxyParams, ImportProxiesParams, ImportedProxies, ProxyInfo, ProxyList,
    SkippedLine, UpdateProxyParams,
};
use luz_config::network::{ProxyId, ProxyUrl};
use luz_control::protocol::types::net::ProxyKind;
use luz_library::proxies::{Change, Entry, ProxyAddress, Taken, lines};
use luz_library::records::DeviceRecord;
use serde_json::Value;

pub(super) use named::{alone_differs, check_named, for_start};
pub(super) use running::switch;

use super::{Context, empty, json};
use crate::service::{Failure, fail};

const MAX_TEXT: usize = 1 << 20;
/// Lines with something in them; the answer has a reason for each that gave no proxy.
const MAX_LINES: usize = 10_000;
const MAX_NAME: usize = 64;
const MAX_LINK: usize = 2008;

pub(super) fn dispatch(ctx: &Context, call: Call) -> Result<Value, Failure> {
    match call {
        Call::ProxiesList => json(list(ctx)?),
        Call::ProxiesAdd(params) => json(add(ctx, params)?),
        Call::ProxiesImport(params) => json(import(ctx, &params)?),
        Call::ProxiesUpdate(params) => json(update(ctx, params)?),
        Call::ProxiesDelete(params) => empty(delete(ctx, &params)),
        Call::ProxiesCheck(params) => json(check::check(ctx, &params)?),
        Call::ProxiesRotate(params) => json(check::rotate(ctx, &params)?),
        _ => Err(fail(ErrorKind::InternalError, "not a method of proxies")),
    }
}

/// The list or a check in it changed: clients ask again.
fn changed(ctx: &Context) {
    ctx.service.hub.broadcast(Event::ProxyChanged(Empty {}));
}

fn info(ctx: &Context, entry: &Entry) -> ProxyInfo {
    let users = named::users(ctx.service, entry.id());
    entry.info(users.into_iter().map(|record| record.id).collect())
}

fn list(ctx: &Context) -> Result<ProxyList, Failure> {
    let entries = ctx.service.proxies.list.list()?;
    let named = named::by_proxy(ctx.service);
    let devices = |id: &str| named.get(id).cloned().unwrap_or_default();
    let infos = entries.iter().map(|entry| entry.info(devices(entry.id())));
    Ok(ProxyList {
        proxies: infos.collect(),
    })
}

/// The address of a URL a client gave.
fn address(url: &ProxyUrl) -> Result<ProxyAddress, Failure> {
    ProxyAddress::from_url(url)
        .map_err(|why| fail(ErrorKind::InvalidParams, why).with_detail("url"))
}

/// A proxy's name; `None` for an empty one.
fn name(text: &str) -> Result<Option<String>, Failure> {
    let ok = text.chars().count() <= MAX_NAME
        && text.trim() == text
        && !text.chars().any(char::is_control);
    if !ok {
        let message =
            "a proxy's name has 1 to 64 characters, no space at its ends and no control characters";
        return Err(fail(ErrorKind::InvalidParams, message).with_detail("name"));
    }
    Ok(Some(text.to_string()).filter(|text| !text.is_empty()))
}

/// A rotation link; `None` for an empty one.
fn link(text: &str) -> Result<Option<String>, Failure> {
    let web = ["http://", "https://"].iter().any(|scheme| {
        text.strip_prefix(scheme)
            .is_some_and(|rest| !rest.is_empty())
    });
    let whole = !text.chars().any(|c| c.is_whitespace() || c.is_control());
    if text.is_empty() || (web && whole && text.chars().count() <= MAX_LINK) {
        return Ok(Some(text.to_string()).filter(|text| !text.is_empty()));
    }
    let message = "a rotation link begins with `http://` or `https://` and has no spaces";
    Err(fail(ErrorKind::InvalidParams, message).with_detail("rotate_url"))
}

fn add(ctx: &Context, params: AddProxyParams) -> Result<ProxyInfo, Failure> {
    let address = address(&params.url)?;
    let named = params.name.map(|given| name(&given.0)).transpose()?;
    let link = params.rotate_url.map(|given| link(&given.0)).transpose()?;
    let list = &ctx.service.proxies.list;
    let entry = list.add(&address, named.flatten(), link.flatten().as_deref())?;
    changed(ctx);
    Ok(info(ctx, &entry))
}

fn import(ctx: &Context, params: &ImportProxiesParams) -> Result<ImportedProxies, Failure> {
    let refused =
        |message: String| Err(fail(ErrorKind::InvalidParams, message).with_detail("text"));
    if params.text.is_empty() || params.text.len() > MAX_TEXT {
        return refused("the text has 1 to 1048576 bytes: one proxy per line".into());
    }
    let read = lines::read(&params.text, params.kind.unwrap_or(ProxyKind::Http));
    if read.len() > MAX_LINES {
        return refused(format!("at most {MAX_LINES} lines at once"));
    }
    let good = read.iter().filter_map(|(_, line)| line.as_ref().ok());
    let addresses: Vec<ProxyAddress> = good.cloned().collect();
    let mut taken = ctx.service.proxies.list.import(&addresses)?.into_iter();
    let mut done = ImportedProxies {
        added: Vec::new(),
        skipped: Vec::new(),
    };
    for (line, read) in read {
        let (reason, listed) = match read {
            Err(why) => (why, None),
            Ok(_) => match taken.next() {
                Some(Taken::Added(entry)) => {
                    done.added.push(entry.info(Vec::new()));
                    continue;
                }
                Some(Taken::Listed(id)) => ("it is in the list already".into(), Some(ProxyId(id))),
                Some(Taken::Full) | None => ("the list is full: delete some first".into(), None),
            },
        };
        done.skipped.push(SkippedLine {
            line,
            reason,
            listed,
        });
    }
    if !done.added.is_empty() {
        changed(ctx);
    }
    Ok(done)
}

/// A changed address reaches the running devices first: when one refuses it, nothing is kept.
fn update(ctx: &Context, params: UpdateProxyParams) -> Result<ProxyInfo, Failure> {
    let desk = &ctx.service.proxies;
    let change = Change {
        address: params.url.as_ref().map(address).transpose()?,
        name: params.name.as_deref().map(name).transpose()?,
        rotate_url: params.rotate_url.as_deref().map(link).transpose()?,
    };
    let _applying = desk.applying();
    let entry = desk.list.get(&params.proxy.0)?;
    let (next, moved) = entry.changed(change)?;
    let told = if moved {
        Some(running::tell_users(ctx, &entry, &next)?)
    } else {
        None
    };
    if let Err(failure) = desk.list.put(next.clone()) {
        if let Some(told) = told {
            told.take_back(ctx);
        }
        return Err(failure);
    }
    changed(ctx);
    Ok(info(ctx, &next))
}

fn delete(ctx: &Context, params: &DeleteProxyParams) -> Result<(), Failure> {
    let desk = &ctx.service.proxies;
    let _applying = desk.applying();
    let entry = desk.list.get(&params.proxy.0)?;
    let users = named::users(ctx.service, entry.id());
    if !users.is_empty() && !params.detach {
        let message =
            "devices use the proxy; with `detach` the stopped ones connect directly from then on";
        return Err(fail(ErrorKind::Conflict, message).with_detail(ids(&users)));
    }
    let mut running = users.clone();
    running.retain(|record| running::runs(ctx, record));
    if !running.is_empty() {
        let message = "running devices use the proxy: give them another one or stop them first";
        return Err(fail(ErrorKind::Conflict, message).with_detail(ids(&running)));
    }
    named::detach(ctx, &users, || desk.list.delete(entry.id()))?;
    changed(ctx);
    Ok(())
}

fn ids(records: &[DeviceRecord]) -> String {
    let ids: Vec<&str> = records.iter().map(|record| record.id.as_str()).collect();
    ids.join(", ")
}
