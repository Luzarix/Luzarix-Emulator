// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `net.conditions`: network conditions on the board's NIC (`buried_eth0`, under both Wi-Fi and the
//! mobile data path), with the guest kernel's queueing disciplines (`netem`, ingress `police`):
//!
//! - outbound: `netem` with the extra round-trip delay, its jitter, the packet loss and the upload
//!   rate;
//! - inbound: an ingress policer at the download rate.
//!
//! All zero clears both. `offline` drops every outbound packet (the link stays up, as a network that
//! has gone silent). Numbers are checked and passed as arguments to `/system/bin/tc` (no shell).

use serde_json::{Value, json};

use crate::ops::{Outcome, run};

const LINK: &str = "buried_eth0";
const TC: &str = "/system/bin/tc";

#[derive(Debug, Default, PartialEq)]
pub struct Conditions {
    pub latency_ms: u32,
    pub jitter_ms: u32,
    pub loss_pct: f64,
    pub down_kbps: u32,
    pub up_kbps: u32,
    pub offline: bool,
}

fn number(params: &Value, name: &str, max: f64) -> Result<f64, (&'static str, String)> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(0.0),
        Some(value) => match value.as_f64() {
            Some(n) if (0.0..=max).contains(&n) => Ok(n),
            _ => Err(("invalid_params", format!("{name} must be a number 0..{max}"))),
        },
    }
}

pub fn parse(params: &Value) -> Result<Conditions, (&'static str, String)> {
    Ok(Conditions {
        latency_ms: number(params, "latency_ms", 10_000.0)? as u32,
        jitter_ms: number(params, "jitter_ms", 5_000.0)? as u32,
        loss_pct: number(params, "loss_pct", 100.0)?,
        down_kbps: number(params, "down_kbps", 10_000_000.0)? as u32,
        up_kbps: number(params, "up_kbps", 10_000_000.0)? as u32,
        offline: params.get("offline").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// The `tc` command lines for `c` (after clearing the old ones).
pub fn commands(c: &Conditions) -> Vec<Vec<String>> {
    let mut lines = Vec::new();
    let loss = if c.offline { 100.0 } else { c.loss_pct };
    if c.latency_ms > 0 || loss > 0.0 || c.up_kbps > 0 {
        let mut netem: Vec<String> = ["qdisc", "replace", "dev", LINK, "root", "netem", "limit", "10000"]
            .iter().map(|s| s.to_string()).collect();
        if c.latency_ms > 0 {
            netem.extend(["delay".into(), format!("{}ms", c.latency_ms)]);
            if c.jitter_ms > 0 {
                netem.push(format!("{}ms", c.jitter_ms.min(c.latency_ms)));
            }
        }
        if loss > 0.0 {
            netem.extend(["loss".into(), format!("{loss:.2}%")]);
        }
        if c.up_kbps > 0 && !c.offline {
            netem.extend(["rate".into(), format!("{}kbit", c.up_kbps)]);
        }
        lines.push(netem);
    }
    if c.down_kbps > 0 && !c.offline {
        let burst = (c.down_kbps / 8).clamp(16, 1024);
        lines.push(["qdisc", "add", "dev", LINK, "handle", "ffff:", "ingress"].iter().map(|s| s.to_string()).collect());
        lines.push(vec!["filter".into(), "add".into(), "dev".into(), LINK.into(), "parent".into(), "ffff:".into(),
                        "protocol".into(), "all".into(), "u32".into(), "match".into(), "u32".into(), "0".into(),
                        "0".into(), "police".into(), "rate".into(), format!("{}kbit", c.down_kbps), "burst".into(),
                        format!("{burst}k"), "drop".into()]);
    }
    lines
}

pub fn set(params: &Value) -> Outcome {
    let conditions = parse(params)?;
    let _ = run(TC, &["qdisc", "del", "dev", LINK, "root"]);
    let _ = run(TC, &["qdisc", "del", "dev", LINK, "ingress"]);
    let lines = commands(&conditions);
    for line in &lines {
        let args: Vec<&str> = line.iter().map(String::as_str).collect();
        run(TC, &args)?;
    }
    Ok(json!({"link": LINK, "applied": !lines.is_empty(), "qdisc": run(TC, &["qdisc", "show", "dev", LINK])?}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_become_tc_lines() {
        let c = parse(&json!({"latency_ms": 120, "jitter_ms": 30, "loss_pct": 1.5, "down_kbps": 2000, "up_kbps": 500}))
            .unwrap();
        let lines = commands(&c);
        assert_eq!(lines[0].join(" "),
                   "qdisc replace dev buried_eth0 root netem limit 10000 delay 120ms 30ms loss 1.50% rate 500kbit");
        assert_eq!(lines[2].join(" "), "filter add dev buried_eth0 parent ffff: protocol all u32 match u32 0 0 \
                   police rate 2000kbit burst 250k drop");
        assert!(commands(&parse(&json!({})).unwrap()).is_empty());
        let offline = commands(&parse(&json!({"offline": true, "down_kbps": 100})).unwrap());
        assert_eq!(offline.len(), 1);
        assert!(offline[0].join(" ").ends_with("loss 100.00%"));
    }

    #[test]
    fn numbers_are_checked() {
        assert!(parse(&json!({"loss_pct": 120})).is_err());
        assert!(parse(&json!({"latency_ms": "100"})).is_err());
        assert!(parse(&json!({"down_kbps": -1})).is_err());
    }
}
