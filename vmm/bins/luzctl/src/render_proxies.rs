// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Text of `proxies …`. The service gives no password and no rotation link, so none can be shown.

use serde_json::Value;

use crate::render::{ago, pairs, table, text};

/// `host:port`, an IPv6 address in brackets.
pub fn place(proxy: &Value) -> String {
    let host = text(&proxy["host"]);
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    format!("{host}:{}", text(&proxy["port"]))
}

/// `socks5://user@host:port`.
fn address(proxy: &Value) -> String {
    let user = proxy["username"].as_str();
    let user = user.map(|user| format!("{user}@")).unwrap_or_default();
    format!("{}://{user}{}", text(&proxy["kind"]), place(proxy))
}

/// `works, 85 ms` or `does not work: …`.
fn state(check: &Value) -> String {
    if check["ok"] != true {
        let why = check["error"].as_str().unwrap_or("no reason given");
        return format!("does not work: {why}");
    }
    match check["latency_ms"].as_u64() {
        Some(ms) => format!("works, {ms} ms"),
        None => "works".into(),
    }
}

/// `198.51.100.7 Berlin, DE`, as much of it as is known, or `-`.
fn exit(check: &Value) -> String {
    let known = |members: [&str; 2], between: &str| {
        let known = members.iter().filter_map(|member| check[member].as_str());
        known.collect::<Vec<_>>().join(between)
    };
    let (address, place) = (known(["exit_ip", ""], ""), known(["city", "country"], ", "));
    match (address.is_empty(), place.is_empty()) {
        (true, true) => "-".into(),
        (true, false) => place,
        (false, true) => address,
        (false, false) => format!("{address} {place}"),
    }
}

/// What sites take the exit for.
fn system(check: &Value) -> Option<&'static str> {
    Some(match check["system"].as_str()? {
        "linux" => "Linux or Android, as the device",
        "windows" => "Windows, not Android",
        "apple" => "macOS or iOS, not Android",
        _ => return None,
    })
}

/// How long an exit address lasts, when it was seen to change by itself.
fn lasts(check: &Value) -> Option<String> {
    Some(match check["exit_lasts_s"].as_u64()? {
        0 => "another one for each connection".into(),
        seconds @ ..120 => format!("changes by itself, once after {seconds} s"),
        seconds => format!("changes by itself, once after {} min", seconds / 60),
    })
}

fn count(list: &Value) -> usize {
    list.as_array().map_or(0, Vec::len)
}

pub fn proxies(list: &Value) -> String {
    let list = list["proxies"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if list.is_empty() {
        return "no proxies: `luzctl proxies add <url>` or `luzctl proxies import <file>`".into();
    }
    let row = |proxy: &Value| {
        let check = &proxy["last_check"];
        let state = match proxy["problem"].as_str() {
            Some(problem) => problem.into(),
            None if check.is_null() => "not checked".into(),
            None => format!("{} ({})", state(check), ago(&check["checked_at_ms"])),
        };
        vec![
            text(&proxy["name"]),
            address(proxy),
            exit(check),
            count(&proxy["devices"]).to_string(),
            text(&proxy["id"]),
            state,
        ]
    };
    let rows: Vec<Vec<String>> = list.iter().map(row).collect();
    let header = ["NAME", "ADDRESS", "EXIT", "DEVICES", "ID", "CHECK"];
    table(&header, &rows)
}

/// One proxy after it was added or changed.
pub fn proxy(proxy: &Value) -> String {
    let yes_no = |member: &str| if proxy[member] == true { "yes" } else { "no" };
    pairs(&[
        ("id", text(&proxy["id"])),
        ("name", text(&proxy["name"])),
        ("address", address(proxy)),
        ("password", yes_no("has_password").into()),
        ("rotation link", yes_no("can_rotate").into()),
        ("devices", count(&proxy["devices"]).to_string()),
    ])
}

/// What one check found.
pub fn check(check: &Value) -> String {
    let mut rows = vec![("check", state(check))];
    if check["ok"] == true {
        rows.push(("exit address", exit(check)));
        rows.extend(lasts(check).map(|lasts| ("", lasts)));
        let told = |member: &str| check[member].as_str().map(str::to_string);
        rows.extend(told("network").map(|network| ("network", network)));
        rows.extend(told("time_zone").map(|zone| ("time zone", zone)));
        rows.extend(system(check).map(|system| ("system", system.into())));
        let udp = if check["udp"] == true {
            "yes"
        } else {
            "no: QUIC and calls of apps do not work"
        };
        rows.push(("UDP", udp.into()));
    }
    pairs(&rows)
}

/// How many lines gave a proxy, and why the others did not.
pub fn imported(done: &Value) -> String {
    let skipped = done["skipped"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut lines = vec![format!("added {}", count(&done["added"]))];
    lines.extend(
        skipped
            .iter()
            .map(|line| format!("line {}: {}", line["line"], text(&line["reason"]))),
    );
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn texts() {
        let works = json!({ "ok": true, "checked_at_ms": 1, "latency_ms": 85,
            "exit_ip": "198.51.100.7", "country": "DE", "udp": false });
        let known = json!({ "ok": true, "checked_at_ms": 1, "exit_ip": "198.51.100.7", "country": "DE", "city": "Berlin",
            "time_zone": "Europe/Berlin", "network": "AS64500 Example Networks", "system": "windows",
            "exit_lasts_s": 320, "udp": true });
        let fails = json!({ "ok": false, "checked_at_ms": 1, "udp": false,
            "error": "the proxy refused the user name or the password" });
        let one = json!({ "id": "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35", "name": "DE 1", "kind": "socks5",
            "host": "192.0.2.10", "port": 1080, "username": "user", "has_password": true, "can_rotate": true,
            "devices": ["a", "b"] });
        let other = json!({ "id": "0b7d9f20-55aa-4c1e-8a77-1f2e3d4c5b6a", "kind": "http", "host": "2001:db8::1",
            "port": 3128, "has_password": false, "can_rotate": false, "devices": [],
            "problem": "its password was sealed on another computer" });
        let out = [
            proxies(&json!({ "proxies": [one, other] })),
            proxies(&json!({ "proxies": [] })),
            proxy(&one),
            check(&works),
            check(&known),
            check(&fails),
            imported(&json!({ "added": [one], "skipped": [
                { "line": 3, "reason": "it is in the list already", "listed": "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35" }] })),
        ];
        insta::assert_snapshot!(out.join("\n\n---\n\n"));
    }
}
