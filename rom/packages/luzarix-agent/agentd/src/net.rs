// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `network.setup`: the guest side of the board's network. The board has one NIC; init renames it
//! from `eth0` to `buried_eth0` (Cuttlefish `rename_eth0`), and this builds on it per mode:
//!
//! - `wifi`: the vendor `virt_wifi` module offers one open network. With the board's kernel the module takes
//!   its name as a parameter (`ssid=`, `rom/kernel/patches`) and is loaded as built and signed. A module without
//!   it (a stock kernel) has the name `VirtWifi` twice — in the SSID element it advertises and in the name a
//!   connection must ask for (`VIRT_WIFI_SSID`, compared with its fixed length 8): a copy with the device's own
//!   SSID (exactly 8 characters, chosen by the host) in both places is loaded instead. Then `wlan0` is created on
//!   `buried_eth0`, Wi-Fi is turned on and joins that network.
//! - `mobile`: Wi-Fi off, the operator's internet APN when the carrier table has none (`mcc`, `mnc`,
//!   `operator`, `apn`), and the RIL running; its data path is `buried_eth0`, configured by the RIL from the
//!   modem (host modem simulator, vsock 9600).
//! - `none`: airplane mode (radio and Wi-Fi off).
//!
//! The RIL runs in every mode, started by init at boot (`luzarix-board.rc`): Android's phone process waits for
//! the radio HAL. Without a mobile network the host's modem has no SIM card. Modes other than `none` turn
//! airplane mode off.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::ops::{Outcome, checked, run, text};

const VENDOR_MODULE: &str = "/vendor_dlkm/lib/modules/virt_wifi.ko";
const DEVICE_DIR: &str = "/data/luzarix";
const DEVICE_MODULE: &str = "/data/luzarix/virt_wifi.ko";
const STOCK_SSID: &[u8] = b"VirtWifi";
const SSID_PARAMETER: &[u8] = b"parmtype=ssid:string"; // in the .modinfo of a module built with the board's patch
const LOWER: &str = "buried_eth0";
const SSID_LEN: usize = 8;

fn link_exists(name: &str) -> bool {
    Path::new("/sys/class/net").join(name).exists()
}

fn wait_for_link(name: &str, timeout: Duration) -> bool {
    let started = Instant::now();
    while !link_exists(name) {
        if started.elapsed() > timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    true
}

/// The vendor module with `ssid` (exactly 8 bytes) in place of every copy of the stock name.
pub fn patched_module(module: &[u8], ssid: &str) -> Result<Vec<u8>, String> {
    if ssid.len() != SSID_LEN {
        return Err(format!("virt_wifi: the SSID must have {SSID_LEN} characters"));
    }
    let mut data = module.to_vec();
    let mut copies = 0;
    let mut at = 0;
    while let Some(found) = data[at..].windows(STOCK_SSID.len()).position(|window| window == STOCK_SSID) {
        let start = at + found;
        data[start..start + SSID_LEN].copy_from_slice(ssid.as_bytes());
        copies += 1;
        at = start + SSID_LEN;
    }
    if copies < 2 {
        return Err(format!("virt_wifi: {copies} copies of the stock SSID, expected the element and the name"));
    }
    Ok(data)
}

/// Whether the module takes the network name as a parameter.
pub fn takes_ssid(module: &[u8]) -> bool {
    module.windows(SSID_PARAMETER.len()).any(|window| window == SSID_PARAMETER)
}

/// `insmod` arguments that load `virt_wifi` with `ssid`: the vendor module with the parameter, or a copy with the
/// name written in.
fn module_load(ssid: &str) -> Result<Vec<String>, (&'static str, String)> {
    let module = fs::read(VENDOR_MODULE).map_err(|e| ("internal_error", format!("{VENDOR_MODULE}: {e}")))?;
    if takes_ssid(&module) {
        return Ok(vec![VENDOR_MODULE.to_owned(), format!("ssid={ssid}")]);
    }
    let patched = patched_module(&module, ssid).map_err(|e| ("internal_error", e))?;
    fs::create_dir_all(DEVICE_DIR).map_err(|e| ("internal_error", e.to_string()))?;
    fs::set_permissions(DEVICE_DIR, fs::Permissions::from_mode(0o700)).map_err(|e| ("internal_error", e.to_string()))?;
    fs::write(DEVICE_MODULE, patched).map_err(|e| ("internal_error", e.to_string()))?;
    fs::set_permissions(DEVICE_MODULE, fs::Permissions::from_mode(0o600))
        .map_err(|e| ("internal_error", e.to_string()))?;
    Ok(vec![DEVICE_MODULE.to_owned()])
}

fn lower_link() -> Outcome {
    if wait_for_link(LOWER, Duration::from_secs(30)) {
        return Ok(json!({}));
    }
    if link_exists("eth0") {
        run("/system/bin/ip", &["link", "set", "eth0", "down"])?;
        run("/system/bin/ip", &["link", "set", "eth0", "name", LOWER])?;
        return Ok(json!({}));
    }
    Err(("vm_state", "the board has no network interface".to_owned()))
}

fn wifi(ssid: &str) -> Outcome {
    if ssid.len() != SSID_LEN {
        return Err(("invalid_params", format!("ssid has exactly {SSID_LEN} characters on this board")));
    }
    lower_link()?;
    let load = module_load(ssid)?;

    airplane_mode(false)?;
    let _ = run("/system/bin/cmd", &["wifi", "set-wifi-enabled", "disabled"]);
    if link_exists("wlan0") {
        run("/system/bin/ip", &["link", "del", "wlan0"])?;
    }
    let _ = run("/system/bin/rmmod", &["virt_wifi"]); // not loaded yet is fine
    run("/system/bin/insmod", &load.iter().map(String::as_str).collect::<Vec<_>>())?;
    run("/system/bin/ip", &["link", "set", LOWER, "up"])?;
    run("/system/bin/ip", &["link", "add", "link", LOWER, "name", "wlan0", "type", "virt_wifi"])?;
    run("/system/bin/cmd", &["wifi", "set-wifi-enabled", "enabled"])?;
    // Wi-Fi needs a moment before it takes a network; the network stays saved and joins later anyway.
    for _ in 0..20 {
        if run("/system/bin/cmd", &["wifi", "status"]).is_ok_and(|status| status.contains("Wifi is enabled")) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    run("/system/bin/cmd", &["wifi", "connect-network", ssid, "open"])?;
    Ok(json!({"mode": "wifi", "ssid": ssid}))
}

/// The operator's internet APN (`apn`, named "<operator> Internet") unless the carrier table already
/// has one for `mcc`/`mnc` (the image's table holds only test networks).
fn ensure_apn(mcc: &str, mnc: &str, operator: &str, apn: &str) -> Outcome {
    let numeric = format!("{mcc}{mnc}");
    let uri = "content://telephony/carriers";
    let existing = run("/system/bin/content", &["query", "--uri", uri, "--projection", "_id", "--where",
                                                &format!("numeric='{numeric}'")])?;
    if existing.contains("_id=") {
        return Ok(json!({"apn": "present"}));
    }
    let binds = [format!("name:s:{operator} Internet"), format!("numeric:s:{numeric}"), format!("mcc:s:{mcc}"),
                 format!("mnc:s:{mnc}"), format!("apn:s:{apn}"), "type:s:default,supl".to_owned(),
                 "protocol:s:IP".to_owned(), "roaming_protocol:s:IP".to_owned()];
    let mut args = vec!["insert", "--uri", uri];
    for bind in &binds {
        args.extend(["--bind", bind.as_str()]);
    }
    run("/system/bin/content", &args)?;
    Ok(json!({"apn": "added"}))
}

fn mobile(params: &Value) -> Outcome {
    let mcc = checked(text(params, "mcc")?, "mcc", |c| c.is_ascii_digit())?;
    let mnc = checked(text(params, "mnc")?, "mnc", |c| c.is_ascii_digit())?;
    let operator = checked(text(params, "operator")?, "operator", |c| !c.is_control() && c != '\'' && c != '"')?;
    let apn = match params.get("apn") {
        Some(_) => checked(text(params, "apn")?, "apn", |c| c.is_ascii_alphanumeric() || ".-_".contains(c))?,
        None => "internet",
    };
    if mcc.len() != 3 || !(2..=3).contains(&mnc.len()) {
        return Err(("invalid_params", "mcc has 3 digits, mnc 2 or 3".to_owned()));
    }
    lower_link()?;
    airplane_mode(false)?;
    let _ = run("/system/bin/cmd", &["wifi", "set-wifi-enabled", "disabled"]);
    let apn = ensure_apn(mcc, mnc, operator, apn)?;
    run("/system/bin/setprop", &["ctl.start", "vendor.ril-daemon"])?; // running since boot on this board
    Ok(json!({"mode": "mobile", "apn": apn["apn"]}))
}

/// Airplane mode through the connectivity service (it turns the radio, Wi-Fi and Bluetooth off or back).
fn airplane_mode(on: bool) -> Outcome {
    let state = if on { "enable" } else { "disable" };
    run("/system/bin/cmd", &["connectivity", "airplane-mode", state])?;
    Ok(json!({}))
}

pub fn setup(params: &Value) -> Outcome {
    match text(params, "mode")? {
        "wifi" => {
            let ssid = checked(text(params, "ssid")?, "ssid", |c| c.is_ascii_alphanumeric() || "_-".contains(c))?;
            wifi(ssid)
        }
        "mobile" => mobile(params),
        "none" => {
            let _ = run("/system/bin/cmd", &["wifi", "set-wifi-enabled", "disabled"]);
            airplane_mode(true)?;
            Ok(json!({"mode": "none"}))
        }
        _ => Err(("invalid_params", "mode must be wifi, mobile or none".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_copies_of_the_name_are_rewritten() {
        let module = b"str VirtWifi\x00 ie \x00\x08VirtWifi\x00".to_vec();
        let patched = patched_module(&module, "Kx7Lm2Qa").unwrap();
        assert_eq!(patched, b"str Kx7Lm2Qa\x00 ie \x00\x08Kx7Lm2Qa\x00".to_vec());
        assert!(patched_module(&module, "short").is_err());
        assert!(patched_module(b"one VirtWifi only", "Kx7Lm2Qa").is_err());
    }

    #[test]
    fn the_board_module_takes_the_name_as_a_parameter() {
        assert!(takes_ssid(b"\x00parm=ssid:SSID of the network\x00parmtype=ssid:string\x00"));
        assert!(!takes_ssid(b"str VirtWifi\x00 ie \x00\x08VirtWifi\x00"));
    }

    #[test]
    fn parameters_are_checked() {
        assert_eq!(setup(&json!({"mode": "satellite"})).unwrap_err().0, "invalid_params");
        assert_eq!(setup(&json!({"mode": "mobile", "mcc": "250", "mnc": "01", "operator": "MTS", "apn": "a b"}))
                       .unwrap_err().0, "invalid_params");
        assert_eq!(setup(&json!({"mode": "mobile", "mcc": "25", "mnc": "99", "operator": "X"})).unwrap_err().0,
                   "invalid_params");
        assert_eq!(setup(&json!({"mode": "mobile", "mcc": "250", "mnc": "99", "operator": "a'b"})).unwrap_err().0,
                   "invalid_params");
        assert_eq!(setup(&json!({"mode": "wifi", "ssid": "a b"})).unwrap_err().0, "invalid_params");
        assert_eq!(setup(&json!({"mode": "wifi", "ssid": "toolongname"})).unwrap_err().0, "invalid_params");
        assert_eq!(setup(&json!({"mode": "wifi", "ssid": "short"})).unwrap_err().0, "invalid_params");
    }
}
