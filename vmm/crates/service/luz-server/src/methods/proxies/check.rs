// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `proxies.check` and `proxies.rotate`: what carries the devices (`luz-net` of the runtime pack) says whether they would
//! reach the internet. A proxy that does not work is a result.

use std::thread;
use std::time::{Duration, Instant};

use luz_api::protocol::ErrorKind;
use luz_api::types::proxies::{CheckProxyParams, CheckService, ProxyCheck, RotateProxyParams};
use luz_fetch::visit::visit;
use luz_library::proxies::Entry;
use luz_runner::proxy_check::{CheckError, Question};

use super::super::Context;
use super::{address, changed};
use crate::service::{Failure, fail};

const LINK_TIMEOUT: Duration = Duration::from_secs(30);
/// Between the link and the first check, and between two checks.
const PAUSE: Duration = Duration::from_secs(2);
/// A provider needs a moment: until then a check that finds the address from before is made again.
const ANOTHER_EXIT: Duration = Duration::from_secs(20);
/// A proxy that does not answer for this long after its link is said to have failed.
const BACK: Duration = Duration::from_secs(60);

/// What `luz-net` finds about a proxy; at most eight at once.
fn ask(ctx: &Context, question: &Question) -> Result<ProxyCheck, Failure> {
    let service = ctx.service;
    let wanted = || service.hub.connected(ctx.client_id);
    let Some(_turn) = service.proxies.turn(wanted) else {
        return Err(fail(ErrorKind::Cancelled, "nobody waits for the check"));
    };
    let found = service.supervisor.runtime().check_proxy(question);
    found.map_err(|error| match error {
        CheckError::NotSupported(why) => fail(ErrorKind::NotSupported, why).with_detail("runtime"),
        CheckError::Failed(why) => fail(ErrorKind::Resource, why),
    })
}

/// Keeps what a check of `entry` found, with what those before it knew.
fn keep(ctx: &Context, entry: &Entry, found: ProxyCheck, by_itself: bool) -> ProxyCheck {
    let checked = entry.followed(found, by_itself);
    // The client has the answer also when the list cannot be written.
    if let Ok(true) = ctx.service.proxies.list.note_check(entry, &checked) {
        changed(ctx);
    }
    checked.found
}

pub(super) fn check(ctx: &Context, params: &CheckProxyParams) -> Result<ProxyCheck, Failure> {
    let service = service(params.service.as_ref())?;
    match (&params.proxy, &params.url) {
        (Some(proxy), None) => {
            let entry = ctx.service.proxies.list.get(&proxy.0)?;
            let url = entry.address()?.url();
            let question = Question {
                url: &url,
                service,
                known: entry.known_exit(),
            };
            let found = ask(ctx, &question)?;
            Ok(keep(ctx, &entry, found, true))
        }
        (None, Some(url)) => {
            let url = address(url)?.url();
            let question = Question {
                service,
                ..Question::about(&url)
            };
            ask(ctx, &question)
        }
        _ => {
            let message = "name a `proxy` of the list, or give the `url` of one that is not in it";
            Err(fail(ErrorKind::InvalidParams, message))
        }
    }
}

/// The address of the service a client names. What only a browser would take as one is refused here, not by each check.
fn service(named: Option<&CheckService>) -> Result<Option<&str>, Failure> {
    let Some(CheckService(address)) = named else {
        return Ok(None);
    };
    let host = address
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .filter(|host| !host.is_empty() && !host.contains('@') && address.len() <= 508);
    if host.is_none() || address.contains(|c: char| c.is_whitespace() || c.is_control()) {
        let message = "the service that tells the exit address needs an https:// address";
        return Err(fail(ErrorKind::InvalidParams, message).with_detail("service"));
    }
    Ok(Some(address))
}

/// Opens the proxy's rotation link, waits until the proxy answers again and checks it.
pub(super) fn rotate(ctx: &Context, params: &RotateProxyParams) -> Result<ProxyCheck, Failure> {
    let service = service(params.service.as_ref())?;
    let entry = ctx.service.proxies.list.get(&params.proxy.0)?;
    let Some(link) = entry.rotate_url()? else {
        let message = "the proxy has no rotation link";
        return Err(fail(ErrorKind::NotSupported, message).with_detail("rotate_url"));
    };
    let url = entry.address()?.url();
    let _rotation = ctx.service.proxies.rotate(entry.id())?;
    // No proxy, so answered at once: a pack that cannot check says so before the exit address is changed.
    ask(ctx, &Question::about("none"))?;
    visit(&link, LINK_TIMEOUT).map_err(|why| {
        let message = format!("the exit address was not changed: {why}");
        fail(ErrorKind::Resource, message).with_detail("rotate_url")
    })?;
    let before = entry.info(Vec::new()).last_check.and_then(|c| c.exit_ip);
    let begin = Instant::now();
    let found = loop {
        thread::sleep(PAUSE);
        let question = Question {
            service,
            ..Question::about(&url)
        };
        let found = ask(ctx, &question)?;
        let same = found.exit_ip.is_some() && found.exit_ip == before;
        let patience = match (found.ok, same) {
            (true, false) => Duration::ZERO,
            (true, true) => ANOTHER_EXIT,
            (false, _) => BACK,
        };
        if begin.elapsed() >= patience {
            break found;
        }
    };
    Ok(keep(ctx, &entry, found, false))
}
