// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The network stack of a start (ADR 0024): `luz-net` of the runtime pack when it is
//! there and the device has a network, else crosvm's libslirp.

use std::path::PathBuf;
use std::sync::Arc;

use luz_device::log::Log;
use luz_device::spec::DeviceSpec;
use luz_links::{NetStack, netstack};
use luz_signals::network::Network;
use serde_json::Value;

/// What a start does about the network stack.
#[derive(Debug, PartialEq, Eq)]
enum Choice {
    /// `luz-net` with the upstream proxy URL (`""`: direct).
    Own(PathBuf, String),
    /// crosvm's own stack, or no network at all.
    Slirp,
}

/// The proxy of a device that uses one of the service's list, in `device.json`: the address is in [`PROXY_ENV`]
/// (`luz-runner`, ADR 0049).
const LISTED: &str = "listed";
/// The variable the service puts that address into.
pub const PROXY_ENV: &str = "LUZVM_PROXY";

/// The upstream proxy's URL (`""`: direct) from `device.json`, or `listed` when that says so.
fn upstream(written: &str, listed: Option<String>) -> Result<String, String> {
    match (written, listed) {
        (LISTED, Some(address)) if !address.is_empty() => Ok(address),
        (LISTED, _) => Err("the service gave no address for the device's proxy".into()),
        (written, _) => Ok(written.into()),
    }
}

/// A proxy needs the own stack: without it the start fails rather than the device going out directly.
fn choose(mode: &str, proxy: &str, exe: Option<PathBuf>) -> Result<Choice, String> {
    match exe {
        _ if mode == "none" => Ok(Choice::Slirp),
        Some(exe) => Ok(Choice::Own(exe, proxy.to_string())),
        None if proxy.is_empty() => Ok(Choice::Slirp),
        None => Err("an upstream proxy needs luz-net in the runtime pack".into()),
    }
}

/// Starts `luz-net` when the device uses it, and tells crosvm so (`own_network`). `listed`: the address of its proxy when
/// that is one of the service's list.
pub fn start(
    spec: &mut DeviceSpec,
    net: &Network,
    log: &Log,
    listed: Option<String>,
) -> Result<Option<Arc<NetStack>>, String> {
    let written = spec.network.get("proxy").and_then(Value::as_str);
    let proxy = upstream(written.unwrap_or(""), listed)?;
    let Choice::Own(exe, proxy) = choose(&net.mode, &proxy, netstack::available(&spec.crosvm))?
    else {
        return Ok(None);
    };
    let stack = NetStack::new(
        exe,
        spec.net_pipe(),
        proxy,
        spec.file("luz-net.log"),
        Arc::new(log.sink()),
    );
    stack.start().map_err(|error| error.to_string())?;
    spec.own_network = true;
    Ok(Some(Arc::new(stack)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_of_the_list_without_its_address_is_no_direct_connection() {
        let address = || Some("socks5://u:p@proxy.example:1080".to_string());
        assert_eq!(upstream(LISTED, address()), Ok(address().unwrap()));
        assert!(upstream(LISTED, None).is_err());
        assert!(upstream(LISTED, Some(String::new())).is_err());
        assert_eq!(upstream("http://h:1", address()), Ok("http://h:1".into()));
        assert_eq!(upstream("", address()), Ok(String::new()));
    }

    #[test]
    fn a_proxy_never_falls_back_to_the_direct_stack() {
        let exe = || Some(PathBuf::from("luz-net.exe"));
        let proxy = "socks5://proxy.example:1080";
        assert!(choose("wifi", proxy, None).is_err());
        assert!(choose("mobile", proxy, None).is_err());
        assert_eq!(choose("none", proxy, None), Ok(Choice::Slirp));
        assert_eq!(choose("none", "", exe()), Ok(Choice::Slirp));
        assert_eq!(choose("wifi", "", None), Ok(Choice::Slirp));
        let own = Choice::Own(PathBuf::from("luz-net.exe"), proxy.into());
        assert_eq!(choose("wifi", proxy, exe()), Ok(own));
    }
}
