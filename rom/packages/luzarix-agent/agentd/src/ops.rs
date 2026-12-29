// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The operations of `luzarix-agent/1`. Each one checks its parameters and runs a fixed system call
//! or a fixed command line (no shell); unknown methods answer `not_supported`.
//!
//! | Method | Params | Result |
//! |---|---|---|
//! | `health` | — | `version`, `uptime_ms`, `boot_completed` |
//! | `time.get` | — | `unix_ms` |
//! | `time.set` | `unix_ms` | `previous_unix_ms`, `unix_ms` (and Android is told, `clock.rs`) |
//! | `timezone.set` | `zone` (tz database name) | — |
//! | `settings.get` | `namespace` (`system`, `secure`, `global`), `key` | `value` |
//! | `settings.put` | `namespace`, `key`, `value` | — |
//! | `prop.set` | `name` (`persist.luzarix.*`, `persist.sys.locale`), `value` | — |
//! | `power.state` | — | `wakefulness` (`Awake`, `Dozing`, `Asleep`), `awake` |
//! | `sensors.active` | — | `sensors` (`handle`, `period_ms`: the sensors Android's clients switched on, the sampling period the sensor service chose; `system`: only Android itself listens) |
//! | `network.setup` | `mode` (`wifi`, `mobile`, `none`), `ssid` (wifi) | `mode`, `ssid?` (`net.rs`) |
//! | `ui.tree` | `windows?`, `all?` (windows + view-only Views), `since?` (generation), `idle_ms?` (≤ 5000) | `generation`, `changed`, `ms`, `xml` (the XML of `uiautomator dump`; `ui.rs`) |
//! | `health.read` | `after?` (entry number) | `started_ms`, `seq`, `entries` (`seq`, `kind`, `process`, `reason`, `at_ms`), `memory` (`total_kb`, `available_kb`) (`health.rs`) |
//! | `memory.give_back` | — | `freed_kb`: the file cache and the unused pages of apps that became free memory (`memory.rs`, ADR 0039, 0054) |
//! | `input.text` | `text` (1–65536 characters, any language) | — (`ime.rs`: committed by `luzarix-ime`; `vm_state` without a focused field) |
//! | `clipboard.get`, `clipboard.set` | —, `text` (≤ 262144 characters) | `text`, — (the text on Android's clipboard; `ime.rs`) |
//! | `events.next` | `after?`, `wait_ms?` (≤ 60000) | `seq`, `rotation`, `clipboard` (`events.rs`) |
//! | `display.rotate` | `rotation` (0–3, null: by the sensors) | `rotation` as it is then |
//! | `fingerprint.status` | — | `enrolled`: the fingers (1–10) added in Android's settings (`fingerprint.rs`) |
//! | `fingerprint.touch` | `finger` (1–10) | — (a finger on the reader) |
//! | `ime.setup` | — | `ime` (the input method selected, null without one) |
//! | `package.files` | `package` | `package`, `updated`, `files` (`name`, `size`) (`package.rs`) |
//! | `package.read` | `package`, `file`, `offset?`, `length?` (≤ 256 KiB) | `data` (base64), `eof` |
//! | `package.install_begin`, `_write`, `_commit`, `_abort` | see `package_install.rs` (ADR 0032) | an app the host sends |
//! | `file.put_begin`, `_write`, `_commit`, `_abort` | see `file_put.rs` | a file into Download |
//! | `trace.begin`, `trace.state`, `trace.read`, `trace.end` | see `trace.rs` (ADR 0045) | a recording of what Android does |
//! | `net.conditions` | `latency_ms`, `jitter_ms`, `loss_pct`, `down_kbps`, `up_kbps`, `offline` | `link`, `applied`, `qdisc` (`netcond.rs`) |
//! | `root.state` | — | `open`, `su`, `adb`: whether a program can become root (ADR 0030; `root.rs`) |
//! | `adb.trust` | `key` (an ADB public key) | — (adbd accepts it from now on; `root.rs`) |

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

pub type Outcome = Result<Value, (&'static str, String)>;

const SETTINGS_NAMESPACES: [&str; 3] = ["system", "secure", "global"];
const PROPS: [&str; 1] = ["persist.sys.locale"];

pub fn handle(line: &str) -> Value {
    let request: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => return json!({"id": null, "error": {"kind": "parse_error", "message": error.to_string()}}),
    };
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let outcome = match request.get("method").and_then(Value::as_str).unwrap_or_default() {
        "health" => health(),
        "power.state" => power_state(),
        "sensors.active" => sensors_active(),
        "time.get" => Ok(json!({"unix_ms": now_ms()})),
        "time.set" => time_set(&params),
        "timezone.set" => timezone_set(&params),
        "settings.get" => settings(&params, false),
        "settings.put" => settings(&params, true),
        "prop.set" => prop_set(&params),
        "network.setup" => crate::net::setup(&params),
        "net.conditions" => crate::netcond::set(&params),
        "ui.tree" => crate::ui::tree(&params),
        "google.id" => crate::google::id(),
        "health.read" => crate::health::read(&params),
        "memory.give_back" => crate::memory::give_back(),
        "input.text" => crate::ime::text(&params),
        "ime.setup" => crate::ime::setup(),
        "clipboard.get" => crate::ime::clipboard(),
        "clipboard.set" => crate::ime::set_clipboard(&params),
        "events.next" => crate::events::next(&params),
        "display.rotate" => crate::events::rotate(&params),
        "fingerprint.status" => crate::fingerprint::status(),
        "fingerprint.touch" => crate::fingerprint::touch(&params),
        "package.files" => crate::package::files(&params),
        "package.read" => crate::package::read(&params),
        "package.install_begin" => crate::package_install::begin(&params),
        "package.install_write" => crate::package_install::write(&params),
        "package.install_commit" => crate::package_install::commit(&params),
        "package.install_abort" => crate::package_install::abort(&params),
        "file.put_begin" => crate::file_put::begin(&params),
        "file.put_write" => crate::file_put::write(&params),
        "file.put_commit" => crate::file_put::commit(&params),
        "file.put_abort" => crate::file_put::abort(&params),
        "trace.begin" => crate::trace::begin(&params),
        "trace.state" => crate::trace::state(&params),
        "trace.read" => crate::trace::read(&params),
        "trace.end" => crate::trace::end(&params),
        "root.state" => crate::root::state(),
        "adb.trust" => crate::root::trust(&params),
        other => Err(("not_supported", format!("no method {other}"))),
    };
    match outcome {
        Ok(result) => json!({"id": id, "result": result}),
        Err((kind, message)) => json!({"id": id, "error": {"kind": kind, "message": message}}),
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn text<'a>(params: &'a Value, name: &str) -> Result<&'a str, (&'static str, String)> {
    params.get(name).and_then(Value::as_str).ok_or(("invalid_params", format!("{name} must be a string")))
}

pub fn checked<'a>(value: &'a str, name: &str, allowed: impl Fn(char) -> bool) -> Result<&'a str, (&'static str, String)> {
    if value.is_empty() || value.len() > 256 || !value.chars().all(allowed) {
        return Err(("invalid_params", format!("{name} has characters that are not allowed")));
    }
    Ok(value)
}

/// Runs a fixed program with its arguments (no shell); stdout on success.
pub fn run(program: &str, args: &[&str]) -> Result<String, (&'static str, String)> {
    let output = Command::new(program).args(args).output().map_err(|e| ("internal_error", format!("{program}: {e}")))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(if output.stderr.is_empty() { &output.stdout } else { &output.stderr });
        return Err(("internal_error", format!("{program} {}: {}", args.first().unwrap_or(&""), detail.trim())));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Whether Android has booted.
pub fn booted() -> bool {
    run("/system/bin/getprop", &["sys.boot_completed"]).is_ok_and(|value| value == "1")
}

fn health() -> Outcome {
    let uptime_ms = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|text| text.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()))
        .map(|seconds| (seconds * 1000.0) as u64)
        .unwrap_or(0);
    Ok(json!({"version": crate::VERSION, "uptime_ms": uptime_ms, "boot_completed": booted()}))
}

/// Whether the screen is on: Android's wakefulness (`Awake`, `Dozing`, `Asleep`).
fn power_state() -> Outcome {
    let dump = run("/system/bin/dumpsys", &["power"])?;
    let wakefulness = wakefulness(&dump).ok_or(("internal_error", "no mWakefulness in dumpsys power".to_owned()))?;
    Ok(json!({"wakefulness": wakefulness, "awake": wakefulness == "Awake"}))
}

fn wakefulness(dump: &str) -> Option<&str> {
    dump.lines().find_map(|line| line.trim().strip_prefix("mWakefulness=")).map(str::trim)
}

/// The sensors Android's clients switched on and the sampling period the sensor service chose for each (its
/// `Sensor Device` part: `0x00000000) active-count = 1; sampling_period(ms) = {66.7}, selected = 66.67 ms; …`): the
/// host sends only as fast as they ask. `system` says that nobody but Android itself listens.
fn sensors_active() -> Outcome {
    let dump = run("/system/bin/dumpsys", &["sensorservice"])?;
    Ok(json!({"sensors": active_sensors(&dump)}))
}

fn active_sensors(dump: &str) -> Vec<Value> {
    let system = only_android_listens(dump);
    dump.lines()
        .filter_map(|line| {
            let (handle, rest) = line.trim().strip_prefix("0x")?.split_once(") active-count = ")?;
            let (count, rest) = rest.split_once(';')?;
            let selected = rest.split("selected = ").nth(1)?.split(" ms").next()?.trim();
            let (handle, count) = (u32::from_str_radix(handle, 16).ok()?, count.trim().parse::<u32>().ok()?);
            let period_ms = selected.parse::<f64>().ok()?;
            (count > 0).then(|| json!({"handle": handle, "period_ms": period_ms, "system": system}))
        })
        .collect()
}

/// Whether all open connections of the sensor service belong to Android itself (uid 1000): it follows how the phone is
/// held, to turn the picture. An app may listen to a sensor made of several others, so every connection counts.
fn only_android_listens(dump: &str) -> bool {
    let connections = dump.split_once(" open event connections\n").and_then(|(_, rest)| rest.split_once(" open direct connections"));
    let Some((events, direct)) = connections.and_then(|(open, _)| open.rsplit_once('\n')) else { return false };
    let mut listeners = events.lines().filter_map(|line| line.split_once("| uid ")?.1.split_whitespace().next());
    direct == "0" && listeners.all(|uid| uid == "1000")
}

fn time_set(params: &Value) -> Outcome {
    let unix_ms = params.get("unix_ms").and_then(Value::as_i64).ok_or(("invalid_params", "unix_ms must be an integer".to_owned()))?;
    if unix_ms < 1_600_000_000_000 {
        return Err(("invalid_params", "unix_ms is before 2020".to_owned()));
    }
    let previous = now_ms();
    let spec = libc::timespec { tv_sec: (unix_ms / 1000) as _, tv_nsec: ((unix_ms % 1000) * 1_000_000) as _ };
    // SAFETY: a plain system call with a timespec that outlives it.
    if unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &spec) } != 0 {
        return Err(("internal_error", std::io::Error::last_os_error().to_string()));
    }
    crate::clock::tell_android();
    Ok(json!({"previous_unix_ms": previous, "unix_ms": now_ms()}))
}

fn timezone_set(params: &Value) -> Outcome {
    let zone = checked(text(params, "zone")?, "zone", |c| c.is_ascii_alphanumeric() || "/_+-".contains(c))?;
    run("/system/bin/cmd", &["alarm", "set-timezone", zone])?;
    Ok(json!({}))
}

fn settings(params: &Value, put: bool) -> Outcome {
    let namespace = text(params, "namespace")?;
    if !SETTINGS_NAMESPACES.contains(&namespace) {
        return Err(("invalid_params", "namespace must be system, secure or global".to_owned()));
    }
    let key = checked(text(params, "key")?, "key", |c| c.is_ascii_alphanumeric() || "_.-".contains(c))?;
    if put {
        let value = checked(text(params, "value")?, "value", |c| !c.is_control())?;
        run("/system/bin/cmd", &["settings", "put", namespace, key, value])?;
        Ok(json!({}))
    } else {
        Ok(json!({"value": run("/system/bin/cmd", &["settings", "get", namespace, key])?}))
    }
}

fn prop_set(params: &Value) -> Outcome {
    let name = checked(text(params, "name")?, "name", |c| c.is_ascii_alphanumeric() || "._-".contains(c))?;
    if !PROPS.contains(&name) && !name.starts_with("persist.luzarix.") {
        return Err(("not_supported", format!("{name} is not on the agent's list")));
    }
    let value = checked(text(params, "value")?, "value", |c| !c.is_control())?;
    run("/system/bin/setprop", &[name, value])?;
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, params: Value) -> Value {
        handle(&json!({"id": 1, "method": method, "params": params}).to_string())
    }

    #[test]
    fn wakefulness_is_read_from_dumpsys() {
        assert_eq!(wakefulness("Power Manager State:\n  mDirty=0x0\n  mWakefulness=Asleep\n"), Some("Asleep"));
        assert_eq!(wakefulness("nothing here"), None);
    }

    #[test]
    fn active_sensors_are_read_from_dumpsys() {
        let dump = concat!(
            "Sensor Device:\nTotal 11 h/w sensors, 2 running 0 disabled clients:\n",
            "0x00000000) active-count = 1; sampling_period(ms) = {66.7}, selected = 66.67 ms; batching_period(ms) = {0.0}, selected = 0.00 ms\n",
            "0x00000005) active-count = 0; sampling_period(ms) = {}, selected = 200.00 ms; batching_period(ms) = {}, selected = 0.00 ms\n",
            "0x00000002) active-count = 2; sampling_period(ms) = {10.0, 20.0}, selected = 10.00 ms; batching_period(ms) = {0.0, 0.0}, selected = 0.00 ms\n",
        );
        let sensor = |handle, period_ms| json!({"handle": handle, "period_ms": period_ms, "system": false});
        assert_eq!(active_sensors(dump), vec![sensor(0, 66.67), sensor(2, 10.0)]);
        assert!(active_sensors("Sensor List:\n0x00000000) Goldfish 3-axis Accelerometer | AOSP\n").is_empty());
    }

    #[test]
    fn android_listens_alone_only_without_any_app() {
        let judge = "\t com.android.server.wm.WindowOrientationListener$AccelSensorJudge | WakeLockRefCount 0 | uid 1000 | cache size 0\n";
        let app = "\t com.example.game.Steps | WakeLockRefCount 0 | uid 10123 | cache size 0\n";
        let dump = |listeners: &str, direct: u32| {
            format!(
                "0x00000000) active-count = 1; sampling_period(ms) = {{66.7}}, selected = 66.67 ms; batching\n\
                 1 open event connections\nConnection Number: 0 \n{listeners}{direct} open direct connections\n\
                 09:41:52 + 0x00000000 pid=  817 uid= 10123 samplingPeriod=   66667us\n"
            )
        };
        assert!(only_android_listens(&dump(judge, 0)));
        assert!(!only_android_listens(&dump(&format!("{judge}{app}"), 0)));
        assert!(!only_android_listens(&dump(judge, 1)));
        assert!(!only_android_listens("another text"));
        assert_eq!(active_sensors(&dump(judge, 0))[0]["system"], true);
    }

    #[test]
    fn unknown_method_and_bad_json() {
        assert_eq!(call("exec", json!({}))["error"]["kind"], "not_supported");
        assert_eq!(handle("{nope")["error"]["kind"], "parse_error");
    }

    #[test]
    fn parameters_are_checked_before_anything_runs() {
        assert_eq!(call("settings.put", json!({"namespace": "vendor", "key": "a", "value": "1"}))["error"]["kind"], "invalid_params");
        assert_eq!(call("settings.put", json!({"namespace": "secure", "key": "a;rm", "value": "1"}))["error"]["kind"], "invalid_params");
        assert_eq!(call("prop.set", json!({"name": "ro.secure", "value": "0"}))["error"]["kind"], "not_supported");
        assert_eq!(call("timezone.set", json!({"zone": "Europe/Berlin; reboot"}))["error"]["kind"], "invalid_params");
        assert_eq!(call("time.set", json!({"unix_ms": 5}))["error"]["kind"], "invalid_params");
        assert_eq!(call("network.setup", json!({"mode": "wifi", "ssid": "x\"; reboot"}))["error"]["kind"], "invalid_params");
        assert_eq!(call("time.get", json!({}))["id"], 1);
    }
}
