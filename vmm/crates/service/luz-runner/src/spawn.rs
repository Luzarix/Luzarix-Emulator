// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What every device runtime shares: `device.json`, a detached process with its error output in the device folder,
//! ending a process tree.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use luz_config::network::NetworkConfig;
use luz_library::settings::Settings;

use crate::region;
use crate::runtime::Launch;
use crate::spec::device_spec;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The process outlives the service: devices keep running when `luzd` exits or restarts.
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Writes the device's `device.json`; its path.
pub(crate) fn write_spec(
    launch: &Launch,
    settings: &Settings,
    cache_dir: &Path,
) -> Result<PathBuf, String> {
    let mut spec = device_spec(
        launch.record,
        &launch.device_dir,
        &launch.image.path,
        &crosvm(settings)?,
        &adb_public_key().unwrap_or_default(),
    );
    spec["layers"] = serde_json::json!(launch.layers);
    spec["cache_dir"] = serde_json::json!(cache_dir);
    spec["cold"] = serde_json::json!(launch.cold);
    let (config, exit) = (&launch.record.config, launch.exit.as_ref());
    spec["time_zone"] = serde_json::json!(region::time_zone(config, exit));
    spec["place"] = region::place(config, exit);
    fs::create_dir_all(&launch.device_dir).map_err(|e| e.to_string())?;
    let path = launch.device_dir.join("device.json");
    let text = serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The address of the proxy of the list that the configuration names. A device that names one and got none does not start:
/// it would go out directly.
pub(crate) fn listed_proxy<'a>(launch: &'a Launch) -> Result<Option<&'a str>, String> {
    let network = launch.record.config.network.as_ref();
    match (
        network.and_then(NetworkConfig::proxy_id),
        launch.proxy.as_deref(),
    ) {
        (None, _) => Ok(None),
        (Some(_), Some(address)) => Ok(Some(address)),
        (Some(_), None) => Err("the address of the device's proxy is missing".into()),
    }
}

/// The crosvm of the runtime pack in use now: a device keeps the one its `device.json` names until its next start.
pub(crate) fn crosvm(settings: &Settings) -> Result<PathBuf, String> {
    settings
        .crosvm()
        .ok_or_else(|| "no runtime pack is installed".into())
}

/// Starts a runtime that outlives the service, its error output in the file `errors`; its process id.
pub(crate) fn detached(mut command: Command, errors: &Path) -> Result<u32, String> {
    let errors = File::create(errors).map_err(|e| format!("{}: {e}", errors.display()))?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(errors);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    }
    let mut child = command.spawn().map_err(|e| not_started(&command, &e))?;
    let pid = child.id();
    // Reaps the process when it ends; supervision goes by process id (adopted devices have no handle).
    thread::spawn(move || child.wait());
    Ok(pid)
}

/// Runs a short command of a runtime without a window; its output, or the last lines of its errors (`failed` without
/// any).
pub(crate) fn output(mut command: Command, failed: &str) -> Result<Vec<u8>, String> {
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().map_err(|e| not_started(&command, &e))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let text = String::from_utf8_lossy(&output.stderr);
    Err(last_lines(&text).unwrap_or_else(|| failed.into()))
}

fn not_started(command: &Command, error: &std::io::Error) -> String {
    format!(
        "could not start {}: {error}",
        command.get_program().display()
    )
}

/// Ends the process `pid` and every process it started.
pub(crate) fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

/// The last three lines of a runtime's error output.
pub(crate) fn last_lines(text: &str) -> Option<String> {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    (!lines.is_empty()).then(|| lines[lines.len().saturating_sub(3)..].join("\n"))
}

/// The user's ADB key, so `adb` on this PC is trusted by the device without a prompt.
fn adb_public_key() -> Option<String> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let key = fs::read_to_string(PathBuf::from(home).join(".android").join("adbkey.pub")).ok()?;
    key_alone(&key)
}

/// The key without the names of the user and the computer behind it: the device's logs, and with them a diagnostic
/// bundle, would hold these.
fn key_alone(line: &str) -> Option<String> {
    line.split_whitespace().next().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::key_alone;

    #[test]
    fn the_key_goes_to_the_device_without_names() {
        assert_eq!(
            key_alone("QAAAAB/+= maria@PC-7\n").as_deref(),
            Some("QAAAAB/+=")
        );
        assert_eq!(key_alone("QAAAAB/+=\r\n").as_deref(), Some("QAAAAB/+="));
        assert_eq!(key_alone(" \n"), None);
    }
}
