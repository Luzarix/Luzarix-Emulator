// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The member `network` of `settings.json` (ADR 0031). A member that is unknown or wrong switches the network off: a
//! typing mistake never opens more than was meant. `access.set_network` checks and writes the same member.

use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};

use luz_api::types::access::NetworkChoice;
use serde::Deserialize;
use serde_json::{Map, Value};

const FILE: &str = "settings.json";
const MEMBER: &str = "network";

/// The other members belong to `luz-library` and to the Manager.
#[derive(Deserialize, Default)]
#[serde(default)]
struct File {
    network: Option<NetworkChoice>,
}

/// What the user asked for, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Wanted {
    pub(super) listen: SocketAddr,
    pub(super) tls: bool,
    /// The user's own certificate chain and its key (PEM).
    pub(super) named: Option<(PathBuf, PathBuf)>,
    pub(super) origins: Vec<String>,
    pub(super) hosts: Vec<String>,
    /// Where tokens below `manage` may send a screen: names in lower case and addresses (ADR 0044).
    pub(super) stream_hosts: Vec<String>,
}

/// `None`: the network stays off, nobody asked for it. `listen` comes before the file's.
pub(super) fn load(config_dir: &Path, listen: Option<&str>) -> Result<Option<Wanted>, String> {
    let text = read(config_dir)?.unwrap_or_else(|| "{}".into());
    let file: File = serde_json::from_str(&text).map_err(|error| format!("{FILE}: {error}"))?;
    let mut member = file.network.unwrap_or_default();
    if let Some(listen) = listen {
        member.listen = Some(listen.into());
    }
    check(member)
}

/// The file's text; `None` without a file.
fn read(config_dir: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(config_dir.join(FILE)) {
        Ok(text) => Ok(Some(text.trim_start_matches('\u{feff}').into())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{FILE}: {error}")),
    }
}

/// Writes the member and leaves the others as they are. A file that cannot be read is not replaced.
pub(super) fn save(config_dir: &Path, choice: &NetworkChoice) -> Result<(), String> {
    let wrong = |error: &dyn std::fmt::Display| format!("{FILE}: {error}");
    let text = read(config_dir)?.unwrap_or_else(|| "{}".into());
    let mut file: Map<String, Value> = serde_json::from_str(&text).map_err(|e| wrong(&e))?;
    if *choice == NetworkChoice::default() {
        file.remove(MEMBER);
    } else {
        let member = serde_json::to_value(choice).map_err(|e| wrong(&e))?;
        file.insert(MEMBER.into(), member);
    }
    let text = serde_json::to_string_pretty(&file).map_err(|e| wrong(&e))? + "\n";
    std::fs::create_dir_all(config_dir).map_err(|e| wrong(&e))?;
    let written = config_dir.join(format!("{FILE}.part"));
    std::fs::write(&written, text).map_err(|e| wrong(&e))?;
    std::fs::rename(&written, config_dir.join(FILE)).map_err(|e| wrong(&e))
}

/// `None`: the network is to be off.
pub(super) fn check(member: NetworkChoice) -> Result<Option<Wanted>, String> {
    let Some(listen) = member.listen else {
        return Ok(None);
    };
    let listen: SocketAddr = listen.parse().map_err(|_| {
        "`network.listen` is an IP address and a port, for example 127.0.0.1:7440".to_string()
    })?;
    let loopback = listen.ip().is_loopback();
    if !loopback && member.tls == Some(false) {
        return Err("every address but loopback uses TLS: remove `network.tls`".into());
    }
    let named = match (member.certificate, member.key) {
        (Some(certificate), Some(key)) => {
            let files = (PathBuf::from(certificate), PathBuf::from(key));
            if !files.0.is_absolute() || !files.1.is_absolute() {
                return Err("`network.certificate` and `network.key` are full paths".into());
            }
            Some(files)
        }
        (None, None) => None,
        _ => return Err("`network.certificate` and `network.key` belong together".into()),
    };
    if named.is_some() && loopback && member.tls != Some(true) {
        return Err("a certificate on loopback needs `network.tls`: true".into());
    }
    Ok(Some(Wanted {
        listen,
        tls: !loopback || member.tls == Some(true),
        named,
        origins: each(&member.origins, origin)?,
        hosts: each(&member.hosts, host)?,
        stream_hosts: each(&member.stream_hosts, stream_host)?,
    }))
}

fn each(values: &[String], check: fn(&str) -> Option<String>) -> Result<Vec<String>, String> {
    let checked = |value: &String| {
        check(value).ok_or_else(|| {
            format!(
                "`network`: `{value}` is neither an origin (https://panel.example) nor a host (pc.example)"
            )
        })
    };
    values.iter().map(checked).collect()
}

/// `scheme://host[:port]` as browsers send it: lower case, without the scheme's own port. No pattern, no `null`.
fn origin(value: &str) -> Option<String> {
    let value = value.to_ascii_lowercase();
    let (scheme, rest) = value.split_once("://")?;
    let scheme_ok = scheme.starts_with(|c: char| c.is_ascii_lowercase())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    let rest_ok = !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._:[]".contains(c));
    let own_port = match scheme {
        "http" => ":80",
        "https" => ":443",
        _ => "",
    };
    let rest = rest.strip_suffix(own_port).unwrap_or(rest);
    (scheme_ok && rest_ok).then(|| format!("{scheme}://{rest}"))
}

/// A name of this computer, without a port. Addresses need no permission.
fn host(value: &str) -> Option<String> {
    let value = value.to_ascii_lowercase();
    let ok = !value.is_empty()
        && value.parse::<IpAddr>().is_err()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c));
    ok.then_some(value)
}

/// A host a screen may go to: a name, or an address as the system writes it. No port, no pattern. A name that ends in a
/// number is refused: systems take `127.1` for an address, and nobody would see which.
fn stream_host(value: &str) -> Option<String> {
    let inside = value.strip_prefix('[').and_then(|v| v.strip_suffix(']'));
    if let Ok(address) = inside.unwrap_or(value).parse::<IpAddr>() {
        return Some(address.to_canonical().to_string());
    }
    let last = value.rsplit('.').next().unwrap_or_default();
    let digits = last.bytes().all(|c| c.is_ascii_digit());
    let number = digits || last.starts_with("0x") || last.starts_with("0X");
    host(value).filter(|_| !number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str, text: &str, listen: Option<&str>) -> Result<Option<Wanted>, String> {
        let dir = std::env::temp_dir().join(format!("luz-net-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), text).unwrap();
        let result = load(&dir, listen);
        std::fs::remove_dir_all(dir).ok();
        result
    }

    #[test]
    fn off_unless_asked() {
        assert_eq!(load(Path::new("no such folder"), None), Ok(None));
        assert_eq!(read("off", r#"{"python":"py"}"#, None), Ok(None));
        let hosts = r#"{"network":{"hosts":["pc.example"]}}"#;
        assert_eq!(read("hosts", hosts, None), Ok(None));
        let asked = read("asked", hosts, Some("127.0.0.1:0")).unwrap().unwrap();
        assert!(!asked.tls && asked.hosts == ["pc.example"]);
    }

    #[test]
    fn tls_beyond_loopback_always() {
        let wanted = |listen: &str, more: &str| {
            let text = format!(r#"{{"network":{{"listen":"{listen}"{more}}}}}"#);
            read("tls", &text, None)
        };
        for listen in [
            "192.0.2.1:7440",
            "0.0.0.0:7440",
            "[::]:7440",
            "[2001:db8::1]:7440",
        ] {
            assert!(wanted(listen, "").unwrap().unwrap().tls, "{listen}");
            assert!(wanted(listen, r#","tls":false"#).is_err(), "{listen}");
        }
        assert!(!wanted("127.0.0.1:7440", "").unwrap().unwrap().tls);
        assert!(!wanted("[::1]:7440", "").unwrap().unwrap().tls);
        // Mapped into IPv6 it is not taken for loopback: the careful side.
        assert!(wanted("[::ffff:127.0.0.1]:7440", "").unwrap().unwrap().tls);
        assert!(
            wanted("127.0.0.1:7440", r#","tls":true"#)
                .unwrap()
                .unwrap()
                .tls
        );
    }

    #[test]
    fn mistakes_switch_it_off() {
        for member in [
            r#"{"listen":"localhost:7440"}"#,
            r#"{"listen":"7440"}"#,
            r#"{"listen":"127.0.0.1:7440","tsl":true}"#,
            r#"{"listen":"127.0.0.1:7440","origins":["*"]}"#,
            r#"{"listen":"127.0.0.1:7440","origins":["null"]}"#,
            r#"{"listen":"127.0.0.1:7440","origins":["https://panel.example/app"]}"#,
            r#"{"listen":"127.0.0.1:7440","origins":["https://*.example"]}"#,
            r#"{"listen":"127.0.0.1:7440","hosts":["pc.example:7440"]}"#,
            r#"{"listen":"127.0.0.1:7440","stream_hosts":["*"]}"#,
            r#"{"listen":"127.0.0.1:7440","stream_hosts":["media.example:8889"]}"#,
            r#"{"listen":"127.0.0.1:7440","stream_hosts":["https://media.example"]}"#,
            r#"{"listen":"127.0.0.1:7440","stream_hosts":["127.1"]}"#,
            r#"{"listen":"127.0.0.1:7440","stream_hosts":["0x7f000001"]}"#,
            r#"{"listen":"127.0.0.1:7440","stream_hosts":["media.example."]}"#,
            r#"{"listen":"192.0.2.1:7440","certificate":"c.pem"}"#,
            r#"{"listen":"127.0.0.1:7440","certificate":"c.pem","key":"k.pem"}"#,
            r#""127.0.0.1:7440""#,
        ] {
            let text = format!(r#"{{"network":{member}}}"#);
            assert!(read("wrong", &text, None).is_err(), "{member}");
        }
        assert!(read("broken", "{", Some("127.0.0.1:0")).is_err());
    }

    #[test]
    fn origins_are_as_browsers_send_them() {
        assert_eq!(
            origin("HTTPS://Panel.Example:443").as_deref(),
            Some("https://panel.example")
        );
        assert_eq!(
            origin("http://localhost:5173").as_deref(),
            Some("http://localhost:5173")
        );
        assert_eq!(origin("panel.example"), None);
    }

    #[test]
    fn stream_hosts_are_compared_as_they_are_kept() {
        for (written, kept) in [
            ("Media.Example", "media.example"),
            ("192.0.2.40", "192.0.2.40"),
            ("[2001:DB8::1]", "2001:db8::1"),
            ("::ffff:192.0.2.40", "192.0.2.40"),
        ] {
            assert_eq!(stream_host(written).as_deref(), Some(kept));
        }
    }
}
