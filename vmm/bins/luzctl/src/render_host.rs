// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Text of `host check` and the graphics line of a device (ADR 0018).

use serde_json::Value;

use crate::render_streams::codec_name;

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("-")
}

/// `ok       gpu.vulkan  NVIDIA … renders the devices …` per check, then every GPU with the one `auto` picks.
pub fn check(report: &Value) -> String {
    let mut lines: Vec<String> = Vec::new();
    for row in report["checks"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        lines.push(format!(
            "{:<8} {:<22} {}",
            text(&row["status"]),
            text(&row["id"]),
            text(&row["message"])
        ));
        if let Some(hint) = row["hint"].as_str() {
            lines.push(format!("{:<31} {hint}", ""));
        }
    }
    lines.extend(gpu_lines(&report["gpu"]));
    lines.extend(encoder_lines(&report["encoders"]));
    lines.extend(limit_lines(&report["limits"]));
    lines.join("\n")
}

/// What the computer has and how many devices of each profile it runs (ADR 0046).
fn limit_lines(limits: &Value) -> Vec<String> {
    let Some(profiles) = limits["profiles"].as_array() else {
        return Vec::new();
    };
    let number = |name: &str| limits[name].as_u64().unwrap_or(0);
    let fast = limits["performance_processors"]
        .as_u64()
        .map(|count| format!(" ({count} of the fastest class)"))
        .unwrap_or_default();
    let speed = limits["disk_write_mib_s"]
        .as_u64()
        .map(|speed| format!(", writes {speed} MiB/s"))
        .unwrap_or_default();
    let mut lines = vec![format!(
        "computer: {} MiB memory, {} processors{fast}, data disk {} MiB free{speed}",
        number("memory_mib"),
        number("processors"),
        number("data_free_mib")
    )];
    for limit in profiles {
        lines.push(format!(
            "{:<12} {} cpus, {} MiB: {} at once (limited by {})",
            text(&limit["profile"]),
            limit["cpus"],
            limit["memory_mib"],
            limit["fits_at_once"],
            text(&limit["bound_by"]).replace('_', " ")
        ));
    }
    lines
}

/// The graphics tier, every GPU (`*` = the one `auto` picks) and the gfxstream check.
fn gpu_lines(gpu: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "graphics tier: {} ({})",
        text(&gpu["tier"]),
        text(&gpu["reason"])
    ));
    let chosen = gpu["chosen"].as_u64();
    for (index, device) in gpu["gpus"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let mark = if chosen == Some(index as u64) {
            "*"
        } else {
            " "
        };
        let issue = device["issue"]
            .as_str()
            .map(|issue| format!("  — {issue}"))
            .unwrap_or_default();
        lines.push(format!(
            "{mark} {} ({}, driver {}, Vulkan {}){issue}",
            text(&device["name"]),
            text(&device["kind"]),
            text(&device["driver"]),
            text(&device["vulkan"])
        ));
    }
    if let Some(probe) = gpu["probe"].as_object() {
        let outcome = if probe.get("ok") == Some(&Value::Bool(true)) {
            "started"
        } else {
            "failed"
        };
        let kept = if probe.get("cached") == Some(&Value::Bool(true)) {
            ", kept result"
        } else {
            ""
        };
        let ms = probe.get("ms").and_then(Value::as_u64).unwrap_or(0);
        lines.push(format!("gfxstream check: {outcome} in {ms} ms{kept}"));
    }
    if let Some(total) = gpu["memory"]["total_mb"].as_u64() {
        let available = gpu["memory"]["available_mb"]
            .as_u64()
            .map(|mb| format!(", {mb} MB available"))
            .unwrap_or_default();
        lines.push(format!("video memory: {total} MB{available}"));
    }
    lines
}

/// `streams as HEVC: NVIDIA HEVC Encoder MFT (hardware)` for each codec a screen can be sent in (1.9).
fn encoder_lines(encoders: &Value) -> Vec<String> {
    let encoders = encoders.as_array().map(Vec::as_slice).unwrap_or_default();
    let line = |encoder: &Value| {
        let codec = codec_name(text(&encoder["codec"]));
        let by = match encoder["hardware"].as_bool() {
            Some(true) => "hardware",
            _ => "software",
        };
        format!("streams as {codec}: {} ({by})", text(&encoder["name"]))
    };
    encoders.iter().map(line).collect()
}

/// `gpu (NVIDIA GeForce GTX 1660)`, `guest-cpu — fallback: …` for a device that reported how it draws.
pub fn graphics(device: &Value) -> Option<String> {
    let graphics = device.get("graphics")?;
    let mode = text(&graphics["mode"]);
    Some(
        match (
            graphics["gpu"]["name"].as_str(),
            graphics["fallback"].as_str(),
        ) {
            (_, Some(fallback)) => format!("{mode} — the GPU was not used: {fallback}"),
            (Some(name), None) => format!("{mode} ({name})"),
            (None, None) => format!("{mode} ({})", text(&graphics["reason"])),
        },
    )
}
