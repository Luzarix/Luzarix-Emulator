// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The `luz-config` members `devices create` sets from its options.

use serde_json::{Value, json};

use crate::args::Words;

/// `--cpus`, `--memory`, the display options, `--network`, `--wallpaper`, `--graphics`, `--layer`, `--power`,
/// `--recovery`, `--app`, `--time-zone` and `--no-root`.
pub fn members(words: &mut Words, config: &mut Value) -> Result<(), String> {
    if let Some(count) = words.number("--cpus")? {
        config["cpu"] = json!({ "count": count });
    }
    if let Some(size) = words.number("--memory")? {
        config["memory"] = json!({ "size_mib": size });
    }
    display(words, config)?;
    if let Some(spec) = words.value("--network") {
        config["network"] = network(&spec)?;
    }
    if let Some(wallpaper) = words.value("--wallpaper") {
        config["wallpaper"] = json!(wallpaper);
    }
    if let Some(mode) = words.value("--graphics") {
        if !["auto", "gpu", "host-cpu", "guest-cpu"].contains(&mode.as_str()) {
            return Err(format!(
                "--graphics is auto, gpu, host-cpu or guest-cpu, not `{mode}`"
            ));
        }
        config["gpu"] = json!({ "mode": mode });
    }
    let layers = words.values("--layer");
    if !layers.is_empty() {
        config["layers"] = json!(layers);
    }
    if let Some(mode) = words.value("--power") {
        if !["performance", "balanced", "eco"].contains(&mode.as_str()) {
            return Err(format!(
                "--power is performance, balanced or eco, not `{mode}`"
            ));
        }
        config["power_mode"] = json!(mode);
    }
    if let Some(when) = words.value("--recovery") {
        config["luz_config"] = json!("1.4");
        config["recovery"] = recovery(&when)?;
    }
    let apps = words.values("--app");
    if !apps.is_empty() {
        config["luz_config"] = json!("1.4");
        config["apps"] = json!(apps);
    }
    if let Some(zone) = words.value("--time-zone") {
        config["luz_config"] = json!("1.4");
        config["time_zone"] = json!(zone);
    }
    if words.flag("--no-root") {
        config["luz_config"] = json!("1.4");
        config["root"] = json!(false);
    }
    Ok(())
}

/// When the service starts the device again: never, after a failure (the default), or also when it is frozen.
fn recovery(when: &str) -> Result<Value, String> {
    match when {
        "off" => Ok(json!({ "after_failure": false })),
        "failure" => Ok(json!({ "after_failure": true })),
        "frozen" => Ok(json!({ "after_failure": true, "when_frozen": true })),
        _ => Err(format!(
            "--recovery is off, failure or frozen, not `{when}`"
        )),
    }
}

fn display(words: &mut Words, config: &mut Value) -> Result<(), String> {
    let mut display = config.get("display").cloned().unwrap_or_else(|| json!({}));
    if let Some(size) = words.value("--size") {
        let (width, height) = pair(&size, 'x').ok_or("--size is WIDTHxHEIGHT")?;
        display["width"] = json!(width);
        display["height"] = json!(height);
    }
    if let Some(dpi) = words.number("--dpi")? {
        display["dpi"] = json!(dpi);
    }
    if words.flag("--keep-on") {
        display["keep_on"] = json!(true);
    }
    if display
        .as_object()
        .is_some_and(|members| !members.is_empty())
    {
        config["display"] = display;
    }
    Ok(())
}

/// `wifi`, `none`, or `mobile:CC[:MCCMNC[:4g]]`.
fn network(spec: &str) -> Result<Value, String> {
    let mut parts = spec.split(':');
    match parts.next() {
        Some("wifi") => Ok(json!({ "mode": "wifi" })),
        Some("none") => Ok(json!({ "mode": "none" })),
        Some("mobile") => {
            let country = parts
                .next()
                .filter(|c| !c.is_empty())
                .ok_or("mobile needs a country: mobile:DE")?;
            let mut network = json!({ "mode": "mobile", "country": country });
            if let Some(operator) = parts.next().filter(|o| !o.is_empty()) {
                network["operator"] = json!(operator);
            }
            if let Some(generation) = parts.next() {
                network["generation"] = json!(generation);
            }
            Ok(network)
        }
        _ => Err(format!(
            "--network is wifi, none or mobile:CC[:MCCMNC[:4g]], not `{spec}`"
        )),
    }
}

fn pair(text: &str, separator: char) -> Option<(u32, u32)> {
    let (a, b) = text.split_once(separator)?;
    Some((a.parse().ok()?, b.parse().ok()?))
}
