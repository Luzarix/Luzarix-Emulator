// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Proxies of the runtime without VMs: a device keeps the address it goes through in a file, a check answers by the name
//! of the proxy's host.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use luz_api::types::proxies::{ExitLocation, ExitSystem, ProxyCheck};
use luz_library::ids::now_ms;
use serde_json::{Value, json};

use crate::proxy_check::{CheckError, Question};

/// What a running device goes through: the URL of its start, then the `upstream` of the last `net.proxy.set`.
pub const PROXY_FILE: &str = "fake-proxy";
/// The file a test puts into a device folder to make that device refuse another proxy.
pub const PROXY_REFUSED_FILE: &str = "fake-proxy-refused";

/// What a check found.
pub(super) type Found = Result<ProxyCheck, CheckError>;

pub(super) fn started(device_dir: &Path, proxy: Option<&str>) -> std::io::Result<()> {
    fs::write(device_dir.join(PROXY_FILE), proxy.unwrap_or("direct"))
}

/// `net.proxy.set`: the answer or the error.
pub(super) fn set(device_dir: &Path, request: &Value) -> Value {
    if device_dir.join(PROXY_REFUSED_FILE).exists() {
        let data = json!({ "kind": "not_supported", "retryable": false });
        let error = json!({ "code": -32000, "message": "no own network stack", "data": data });
        return json!({ "jsonrpc": "2.0", "id": request["id"], "error": error });
    }
    let upstream = request["params"]["upstream"].to_string();
    fs::write(device_dir.join(PROXY_FILE), upstream).expect("fake proxy");
    json!({ "jsonrpc": "2.0", "id": request["id"], "result": {} })
}

/// `old…`: the pack cannot check; `down…`: the proxy does not work; others do after a moment, `busy…` with as many
/// milliseconds as checks of such proxies ran at the same time. `moves…`: another exit address each time. What was asked of a service
/// comes from another address; the place and the system are left out for a known one.
pub(super) fn check(question: &Question) -> Found {
    static MOVES: AtomicU32 = AtomicU32::new(0);
    let url = question.url;
    static RUNNING: AtomicU32 = AtomicU32::new(0);
    let host = url.rsplit(['@', '/']).next().unwrap_or_default();
    if host.starts_with("old") {
        return Err(CheckError::NotSupported("an old pack".into()));
    }
    let counted = u32::from(host.starts_with("busy"));
    let running = RUNNING.fetch_add(counted, Ordering::SeqCst) + 1;
    thread::sleep(Duration::from_millis(200));
    RUNNING.fetch_sub(counted, Ordering::SeqCst);
    let ok = !host.starts_with("down");
    let exit = match question.service {
        _ if host.starts_with("moves") => 100 + MOVES.fetch_add(1, Ordering::SeqCst) % 100,
        Some(_) => 10,
        None => 9,
    };
    let exit = format!("203.0.113.{exit}");
    let asked = ok && question.known != Some(exit.as_str());
    let told = |fact: &str| asked.then(|| fact.to_string());
    Ok(ProxyCheck {
        ok,
        checked_at_ms: now_ms(),
        latency_ms: ok.then_some(running),
        exit_ip: ok.then_some(exit),
        country: ok.then(|| "NL".into()),
        city: told("Amsterdam"),
        time_zone: told("Europe/Amsterdam"),
        location: asked.then_some(ExitLocation {
            latitude: 52.3,
            longitude: 4.9,
        }),
        network: told("AS64500 Example Networks"),
        system: asked.then_some(ExitSystem::Linux),
        exit_lasts_s: None,
        udp: ok && url.starts_with("socks5"),
        error: (!ok).then(|| format!("{host} does not answer")),
    })
}
