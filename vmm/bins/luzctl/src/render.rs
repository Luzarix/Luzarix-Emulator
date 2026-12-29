// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Text output: tables for lists, `key  value` lines for one object. Stable for scripts that read text;
//! scripts that need every member use `--json`.

use serde_json::Value;

pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "-".into(),
        other => other.to_string(),
    }
}

/// Columns padded to their widest cell; the last column is not padded.
pub(crate) fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = header.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let line = |cells: Vec<String>| {
        let last = cells.len().saturating_sub(1);
        let padded: Vec<String> = cells
            .into_iter()
            .enumerate()
            .map(|(i, cell)| {
                if i == last {
                    cell
                } else {
                    format!("{cell:<width$}", width = widths[i])
                }
            })
            .collect();
        padded.join("  ").trim_end().to_string()
    };
    let mut lines = vec![line(header.iter().map(|h| (*h).to_string()).collect())];
    lines.extend(rows.iter().map(|row| line(row.clone())));
    lines.join("\n")
}

pub(crate) fn pairs(rows: &[(&str, String)]) -> String {
    let width = rows.iter().map(|(key, _)| key.len()).max().unwrap_or(0);
    rows.iter()
        .map(|(key, value)| format!("{key:<width$}  {value}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn devices(list: &Value) -> String {
    let rows: Vec<Vec<String>> = list["devices"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|device| {
            vec![
                text(&device["name"]),
                state(device),
                text(&device["adb_port"]),
                text(&device["creator"]),
                text(&device["config"]["image"]["id"]),
                text(&device["id"]),
            ]
        })
        .collect();
    table(&["NAME", "STATE", "ADB", "CREATOR", "IMAGE", "ID"], &rows)
}

/// A stopped device that goes on at its next start is suspended (ADR 0040).
fn state(device: &Value) -> String {
    if device["suspended"] == true {
        return "suspended".into();
    }
    text(&device["state"])
}

/// `key=value` of every label, or `-`.
/// The words of a list, `-` for none.
fn names(list: &Value) -> String {
    let words = list.as_array().into_iter().flatten().map(text);
    Some(words.collect::<Vec<_>>().join(" "))
        .filter(|joined| !joined.is_empty())
        .unwrap_or_else(|| "-".into())
}

fn labels(device: &Value) -> String {
    device["labels"]
        .as_object()
        .map(|labels| {
            labels
                .iter()
                .map(|(k, v)| format!("{k}={}", text(v)))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|joined| !joined.is_empty())
        .unwrap_or_else(|| "-".into())
}

/// The mode, and whether the device's connections go through a proxy; never the address of one: it holds a password.
fn network(network: &Value) -> String {
    let mode = network["mode"].as_str().unwrap_or("wifi");
    match network["proxy_id"].as_str() {
        Some(id) => format!("{mode}, proxy {id}"),
        None if network["proxy"].is_string() => format!("{mode}, a proxy of its own"),
        None => mode.into(),
    }
}

pub fn device(device: &Value) -> String {
    let config = &device["config"];
    let display = &config["display"];
    let size = match (display["width"].as_u64(), display["height"].as_u64()) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        _ => "default".into(),
    };
    let mut rows = vec![
        ("name", text(&device["name"])),
        ("id", text(&device["id"])),
        ("state", state(device)),
        ("adb", format!("127.0.0.1:{}", text(&device["adb_port"]))),
        ("creator", text(&device["creator"])),
        ("image", text(&config["image"]["id"])),
        ("screen", size),
        ("network", network(&config["network"])),
        (
            "root",
            if config["root"] == false { "off" } else { "on" }.into(),
        ),
        ("apps", names(&config["apps"])),
        ("labels", labels(device)),
    ];
    if let Some(boot) = device["boot_ms"].as_u64() {
        rows.push(("boot", format!("{:.1} s", boot as f64 / 1000.0)));
    }
    if let Some(why) = device["restored"]["refused"].as_str() {
        rows.push(("booted", format!("the saved state was not used: {why}")));
    }
    if let Some(error) = device["error"].as_str() {
        rows.push(("error", error.to_string()));
    }
    let notices = device["notices"].as_array();
    for notice in notices.map(Vec::as_slice).unwrap_or_default() {
        let message = notice["message"].as_str().unwrap_or("-");
        rows.push(("notice", message.to_string()));
    }
    if let Some(graphics) = crate::render_host::graphics(device) {
        rows.push(("graphics", graphics));
    }
    if let Some(issues) = device["health"]
        .as_array()
        .filter(|issues| !issues.is_empty())
    {
        rows.push(("health", health_summary(issues)));
    }
    pairs(&rows)
}

/// `anr 41, native_crash 2`: the counts of each kind, in the order of the newest issue.
fn health_summary(issues: &[Value]) -> String {
    let mut kinds: Vec<(String, u64)> = Vec::new();
    for issue in issues {
        let kind = text(&issue["kind"]);
        let count = issue["count"].as_u64().unwrap_or(0);
        match kinds.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, total)) => *total += count,
            None => kinds.push((kind, count)),
        }
    }
    kinds
        .iter()
        .map(|(kind, count)| format!("{kind} {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `vm.health`: one row per kind and process, the newest first, then the guest's memory.
pub fn health(report: &Value) -> String {
    let issues = report["issues"].as_array().cloned().unwrap_or_default();
    let mut out = if issues.is_empty() {
        "no trouble since the device started".to_string()
    } else {
        let rows: Vec<Vec<String>> = issues
            .iter()
            .map(|issue| {
                vec![
                    text(&issue["kind"]),
                    text(&issue["process"]),
                    text(&issue["count"]),
                    issue["reason"].as_str().unwrap_or("").to_string(),
                ]
            })
            .collect();
        table(&["KIND", "PROCESS", "COUNT", "REASON"], &rows)
    };
    if let (Some(available), Some(total)) = (
        report["memory"]["available_mib"].as_u64(),
        report["memory"]["total_mib"].as_u64(),
    ) {
        out.push_str(&format!(
            "
memory  {available} MB of {total} MB available"
        ));
    }
    out
}

/// `3 d ago`; `never` without a time.
pub(crate) fn ago(at_ms: &Value) -> String {
    let Some(at) = at_ms.as_u64() else {
        return "never".into();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let minutes = now.saturating_sub(at) / 60_000;
    match minutes {
        0 => "just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..2880 => format!("{} h ago", minutes / 60),
        _ => format!("{} d ago", minutes / 1440),
    }
}

/// Every top-level member of an object, one per line.
pub fn fields(object: &Value) -> String {
    let rows: Vec<(&str, String)> = object
        .as_object()
        .map(|members| members.iter().map(|(k, v)| (k.as_str(), text(v))).collect())
        .unwrap_or_default();
    pairs(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_library::{images, service};
    use serde_json::json;

    fn phone() -> Value {
        json!({
            "id": "6f1c2a7e-3b9d-4e15-9a0c-2d4b8e7f1a35", "name": "Phone 1", "labels": { "team": "qa" },
            "creator": "luzctl", "created_at_ms": 1, "state": "running", "adb_port": 7100, "boot_ms": 24100,
            "config": { "luz_config": "1.1", "profile": "testing", "image": { "id": "android-17-x86_64-luz" },
                "display": { "width": 720, "height": 1280 }, "network": { "mode": "mobile", "country": "DE" } }
        })
    }

    #[test]
    fn texts() {
        let image_list = json!({ "images": [{ "id": "android-17-x86_64-luz", "version": "2026.12.6", "android": "17",
            "arch": "x86_64", "source": "catalog", "devices": 1, "size_bytes": 2_440_000_000u64 }] });
        let service_info = json!({ "server": "luzd/0.1.0", "runtime": "luzvm", "host": { "hypervisor_ready": true },
            "devices": { "total": 2, "running": 1 }, "clients": 1, "data_dir": "D:/data", "images_dir": "D:/data/images" });
        let out = [
            devices(&json!({ "devices": [phone()] })),
            device(&phone()),
            images(&image_list),
            service(&service_info),
            devices(&json!({ "devices": [] })),
            health(
                &json!({ "issues": [{ "kind": "anr", "process": "com.android.phone", "count": 41,
                "reason": "failed to complete startup", "first_ms": 1, "last_ms": 2 }],
                "memory": { "total_mib": 1967, "available_mib": 539 } }),
            ),
            health(&json!({ "issues": [] })),
        ];
        insta::assert_snapshot!(out.join("\n\n---\n\n"));
    }
}
