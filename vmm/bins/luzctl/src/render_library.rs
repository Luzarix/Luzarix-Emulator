// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Text of the service, the installed images and layers, the release's catalog, runtime packs, operators and profiles.

use serde_json::Value;

use crate::render::{pairs, table, text};

fn rows<'a>(list: &'a Value, member: &str) -> &'a [Value] {
    list[member]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// Megabytes as people read them.
pub fn megabytes(bytes: &Value) -> String {
    format!("{} MB", bytes.as_u64().unwrap_or(0) / 1_000_000)
}

pub fn service(info: &Value) -> String {
    let mut lines = vec![
        ("server", text(&info["server"])),
        ("runtime", text(&info["runtime"])),
        (
            "hypervisor",
            if info["host"]["hypervisor_ready"] == true {
                "ready".into()
            } else {
                "not ready".into()
            },
        ),
        (
            "devices",
            format!(
                "{} ({} running)",
                text(&info["devices"]["total"]),
                text(&info["devices"]["running"])
            ),
        ),
        ("clients", text(&info["clients"])),
        ("data", text(&info["data_dir"])),
        ("images", text(&info["images_dir"])),
    ];
    for problem in rows(info, "problems") {
        lines.push(("missing", text(&problem["message"])));
    }
    pairs(&lines)
}

pub fn layers(list: &Value) -> String {
    let rows: Vec<Vec<String>> = rows(list, "layers")
        .iter()
        .map(|layer| {
            vec![
                text(&layer["id"]),
                text(&layer["name"]),
                text(&layer["kind"]),
                format!("{} {}", text(&layer["arch"]), text(&layer["api_level"])),
                text(&layer["devices"]),
                megabytes(&layer["size_bytes"]),
            ]
        })
        .collect();
    table(&["ID", "NAME", "KIND", "FOR", "DEVICES", "SIZE"], &rows)
}

pub fn images(list: &Value) -> String {
    let rows: Vec<Vec<String>> = rows(list, "images")
        .iter()
        .map(|image| {
            vec![
                text(&image["id"]),
                text(&image["version"]),
                text(&image["android"]),
                text(&image["arch"]),
                text(&image["source"]),
                text(&image["devices"]),
                megabytes(&image["size_bytes"]),
                match &image["prepared"] {
                    Value::Null => "-".into(),
                    prepared => megabytes(&prepared["size_bytes"]),
                },
            ]
        })
        .collect();
    table(
        &[
            "ID", "VERSION", "ANDROID", "ARCH", "SOURCE", "DEVICES", "SIZE", "PREPARED",
        ],
        &rows,
    )
}

/// `release 0.1.0 (dev) from https://…`, then what it carries.
pub fn catalog(catalog: &Value) -> String {
    let rows: Vec<Vec<String>> = rows(catalog, "items")
        .iter()
        .map(|item| {
            let installed = if item["installed"] == true {
                "installed"
            } else {
                "-"
            };
            vec![
                text(&item["kind"]),
                text(&item["id"]),
                text(&item["version"]),
                text(&item["android"]),
                text(&item["arch"]),
                megabytes(&item["download_bytes"]),
                megabytes(&item["size_bytes"]),
                installed.into(),
            ]
        })
        .collect();
    let header = [
        "KIND", "ID", "VERSION", "ANDROID", "ARCH", "DOWNLOAD", "SIZE", "STATE",
    ];
    format!(
        "release {} ({}) from {}\n{}",
        text(&catalog["release"]),
        text(&catalog["channel"]),
        text(&catalog["source"]),
        table(&header, &rows)
    )
}

/// The installed runtime packs, then the one devices start with when it is not one of them.
pub fn runtimes(list: &Value) -> String {
    let rows: Vec<Vec<String>> = rows(list, "runtimes")
        .iter()
        .map(|pack| {
            let state = if pack["in_use"] == true {
                "in use"
            } else {
                "-"
            };
            vec![
                text(&pack["version"]),
                megabytes(&pack["size_bytes"]),
                state.into(),
                text(&pack["path"]),
            ]
        })
        .collect();
    let mut out = table(&["VERSION", "SIZE", "STATE", "PATH"], &rows);
    let in_use = &list["in_use"];
    match in_use["origin"].as_str() {
        None => out.push_str("\nno runtime pack is installed: `luzctl runtime pull`"),
        Some("installed") => {}
        Some(origin) => out.push_str(&format!(
            "\nin use: {} of the {origin} at {}",
            in_use["version"].as_str().unwrap_or("a pack"),
            text(&in_use["path"])
        )),
    }
    out
}

pub fn operators(list: &Value) -> String {
    let mut out: Vec<Vec<String>> = Vec::new();
    for country in rows(list, "countries") {
        for operator in rows(country, "operators") {
            let technologies: Vec<String> =
                rows(operator, "technologies").iter().map(text).collect();
            out.push(vec![
                text(&country["country"]),
                text(&country["name"]),
                text(&operator["numeric"]),
                text(&operator["name"]),
                technologies.join(" "),
            ]);
        }
    }
    table(&["COUNTRY", "NAME", "CODE", "OPERATOR", "NETWORK"], &out)
}

/// What each profile stands for.
pub fn profiles(list: &Value) -> String {
    let rows: Vec<Vec<String>> = rows(list, "profiles")
        .iter()
        .map(|profile| {
            let given = &profile["defaults"];
            let screen = &given["display"];
            vec![
                text(&profile["id"]),
                text(&given["cpu"]["count"]),
                text(&profile["cpu_limit"]),
                format!("{} MB", text(&given["memory"]["size_mib"])),
                format!("{}x{}", text(&screen["width"]), text(&screen["height"])),
                format!("{} Hz", text(&screen["refresh_hz"])),
                format!("{} MB", text(&given["disks"]["userdata_size_mib"])),
                text(&given["power_mode"]),
            ]
        })
        .collect();
    let header = [
        "PROFILE", "CPUS", "AT MOST", "MEMORY", "SCREEN", "RATE", "DATA", "POWER",
    ];
    table(&header, &rows)
}

/// `download   42 %  516 of 1230 MB` for one `pull.progress`, `settle     60 %` for one `image.prepare_progress`.
pub fn progress(event: &Value) -> String {
    let stage = text(&event["stage"]);
    let percent = event["percent"].as_u64().unwrap_or(0);
    let megabyte = 1_000_000.0;
    let (bytes, total) = (
        event["bytes"].as_f64().unwrap_or(0.0) / megabyte,
        event["total"].as_f64().unwrap_or(0.0) / megabyte,
    );
    match stage.as_str() {
        "download" | "unpack" => {
            format!("{stage:<8} {percent:>3} %  {bytes:.0} of {total:.0} MB")
        }
        _ => format!("{stage:<8} {percent:>3} %"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn texts() {
        let source = "https://github.com/Luzarix/Luzarix-Emulator/releases";
        let catalog_of = json!({ "source": source, "release": "0.1.0", "channel": "dev", "items": [
            { "kind": "runtime", "id": "runtime-windows-x86_64", "version": "0.1.0", "os": "windows", "arch": "x86_64",
              "size_bytes": 52_428_800, "download_bytes": 20_971_520, "installed": true },
            { "kind": "image", "id": "android-17-x86_64-luz", "version": "2026.12.6", "android": "17", "arch": "x86_64",
              "size_bytes": 2_577_399_808u64, "download_bytes": 1_181_116_006, "installed": false }] });
        let packs = json!({ "runtimes": [
            { "version": "0.1.1", "size_bytes": 52_428_800, "in_use": true, "path": "D:/data/runtime-packs/0.1.1" },
            { "version": "0.1.0", "size_bytes": 51_428_800, "in_use": false, "path": "D:/data/runtime-packs/0.1.0" }],
            "in_use": { "origin": "installed", "version": "0.1.1", "path": "D:/data/runtime-packs/0.1.1" } });
        let named = json!({ "runtimes": [],
            "in_use": { "origin": "settings", "version": "0.2.8", "path": "D:/data/pack" } });
        let list = json!({ "countries": [{ "country": "DE", "name": "Germany", "operators": [
            { "numeric": "26201", "name": "Telekom", "technologies": ["2g", "4g", "5g"] },
            { "numeric": "26202", "name": "Vodafone", "technologies": ["2g", "4g"] }] }] });
        let every = json!({ "profiles": [{ "id": "minimal", "cpu_limit": 2, "defaults": {
            "cpu": { "count": 2 }, "memory": { "size_mib": 2048 }, "disks": { "userdata_size_mib": 6144 },
            "display": { "width": 720, "height": 1280, "refresh_hz": 30 }, "power_mode": "eco" } }] });
        let installed = json!({ "images": [
            { "id": "android-17-x86_64-luz", "version": "2026.12.6", "android": "17", "arch": "x86_64",
              "source": "catalog", "devices": 2, "size_bytes": 2_577_399_808u64,
              "prepared": { "prepared_at_ms": 1_766_500_000_000u64, "size_bytes": 1_650_000_000 } },
            { "id": "android-15-x86_64-luz", "version": "2026.12.1", "android": "15", "arch": "x86_64",
              "source": "imported", "devices": 0, "size_bytes": 2_377_399_808u64 }] });
        let out = [
            images(&installed),
            service(
                &json!({ "server": "luzd/0.1.0", "runtime": "luzvm", "host": { "hypervisor_ready": false },
                "devices": { "total": 0, "running": 0 }, "clients": 1, "data_dir": "D:/data", "images_dir": "D:/data/images",
                "problems": [{ "id": "runtime_pack", "message": "no runtime pack is installed" },
                    { "id": "images_folder", "message": "no images folder D:/data/images" }] }),
            ),
            catalog(&catalog_of),
            runtimes(&packs),
            runtimes(&named),
            runtimes(&json!({ "runtimes": [] })),
            operators(&list),
            profiles(&every),
            progress(
                &json!({ "stage": "download", "percent": 42, "bytes": 516_000_000, "total": 1_230_000_000 }),
            ),
            progress(&json!({ "stage": "install", "percent": 100, "bytes": 1, "total": 1 })),
        ];
        insta::assert_snapshot!(out.join("\n\n---\n\n"));
    }
}
