// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a saved state remembers of the machine it was saved on (`luz_snapshot::Machine`).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use luz_snapshot::{Machine, layer_file};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::spec::DeviceSpec;
use crate::vm;

/// Members of `device.json` that Android does not notice when they change between two starts, that it is told after each
/// of them (the time zone), or that the machine tells in another way (crosvm by its hash, layers by their files).
const NOT_SEEN: &[&str] = &[
    "name",
    "device_dir",
    "crosvm",
    "adb_port",
    "window",
    "adb_public_key",
    "keep_screen_on",
    "time_zone",
    "place",
    "layers",
    "cache_dir",
    "power_mode",
    "snapshots",
    "cold",
    "resume_from",
];

/// The machine crosvm makes of `spec` with `args` (without `--restore`).
pub(super) fn machine(spec: &DeviceSpec, args: &[OsString]) -> io::Result<Machine> {
    let layers = spec.layers.iter().map(|layer| layer_file(layer));
    Ok(Machine {
        crosvm_sha256: file_sha256(&spec.crosvm)?,
        host: host(),
        settings: settings(spec)?,
        layers: layers.collect::<io::Result<_>>()?,
        command_sha256: command_sha256(spec, args),
    })
}

fn settings(spec: &DeviceSpec) -> io::Result<Map<String, Value>> {
    let Value::Object(mut settings) = serde_json::to_value(spec).map_err(io::Error::other)? else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    settings.retain(|name, _| !NOT_SEEN.contains(&name.as_str()));
    // The proxy is the host's business, and its address may hold a password.
    if let Some(network) = settings.get_mut("network").and_then(Value::as_object_mut) {
        network.remove("proxy");
    }
    Ok(settings)
}

fn command_sha256(spec: &DeviceSpec, args: &[OsString]) -> String {
    let mut hash = Sha256::new();
    for arg in args {
        hash.update(arg.to_string_lossy().as_bytes());
        hash.update([0]);
    }
    for (name, value) in vm::environment(spec) {
        hash.update(format!("{name}={value}\0"));
    }
    hex(hash)
}

fn file_sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut step = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut step)? {
            0 => return Ok(hex(hash)),
            count => hash.update(&step[..count]),
        }
    }
}

fn hex(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The processor decides what a guest may use, the build of Windows how its hypervisor keeps the processors' state.
#[cfg(windows)]
fn host() -> BTreeMap<String, String> {
    use luz_platform::registry::local_machine_string;
    const PROCESSOR: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    const SYSTEM: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let read = |key, name| local_machine_string(key, name).ok().flatten();
    let parts = [
        ("processor", read(PROCESSOR, "ProcessorNameString")),
        ("processor model", read(PROCESSOR, "Identifier")),
        ("Windows build", read(SYSTEM, "CurrentBuildNumber")),
    ];
    parts
        .into_iter()
        .filter_map(|(part, value)| Some((part.to_string(), value?.trim().to_string())))
        .collect()
}

#[cfg(not(windows))]
fn host() -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn spec(members: Value) -> DeviceSpec {
        let mut spec = json!({"uuid": "u", "name": "n", "device_dir": "d", "image_dir": "i",
            "crosvm": std::env::current_exe().unwrap()});
        for (name, value) in members.as_object().unwrap() {
            spec[name] = value.clone();
        }
        serde_json::from_value(spec).unwrap()
    }

    fn refused(before: Value, after: Value) -> Option<String> {
        let args = [OsString::from("run-mp")];
        let before = machine(&spec(before), &args).unwrap();
        let after = machine(&spec(after), &args).unwrap();
        before.same_as(&after).err().map(|why| why.to_string())
    }

    #[test]
    fn what_android_has_seen_must_stay_and_the_rest_may_change() {
        let proxy = json!({"mode": "wifi", "proxy": "socks5://u:p@h:1"});
        assert_eq!(
            refused(
                json!({"name": "a", "adb_port": 7100, "network": {"mode": "wifi"}, "time_zone": "computer"}),
                json!({"name": "b", "adb_port": 7101, "power_mode": "eco", "network": proxy,
                    "time_zone": "Europe/Helsinki", "place": {"latitude": 60.2, "longitude": 24.9}}),
            ),
            None
        );
        let changed = [
            (json!({"cpus": 4}), "cpus"),
            (json!({"extra_boot": {"a": "1"}}), "extra_boot"),
            (json!({"network": {"mode": "none"}}), "network"),
        ];
        for (after, name) in changed {
            let why = refused(json!({}), after).unwrap();
            assert!(why.contains(&format!("setting `{name}`")), "{why}");
        }
    }

    #[test]
    fn the_password_of_a_proxy_is_not_kept() {
        let with = spec(json!({"network": {"mode": "wifi", "proxy": "http://u:secret@h:1"}}));
        let kept = serde_json::to_string(&machine(&with, &[]).unwrap()).unwrap();
        assert!(!kept.contains("secret"), "{kept}");
    }
}
