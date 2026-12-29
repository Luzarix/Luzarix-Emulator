// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The address of a proxy: read from a URL, written as one for `luz-net`. What is wrong with one is said in words that
//! never repeat what was given: it may be a password in a wrong place.

use std::fmt;
use std::fmt::Write;

use luz_config::network::ProxyUrl;
use luz_control::protocol::types::net::{ProxyKind, Upstream};

const MAX_HOST: usize = 253;
const MAX_LOGIN: usize = 1024;
/// SOCKS5 sends the lengths of both in one byte each (RFC 1929).
const MAX_LOGIN_SOCKS5: usize = 255;

pub const HTTPS: &str = "`https://` proxies (TLS to the proxy itself) do not work here; what is sold as an \"HTTPS proxy\" is nearly \
                         always `http://`: write that";
pub const IPV6: &str = "a proxy is reached by a name or an IPv4 address, not by an IPv6 address";
const SCHEME: &str = "a proxy begins with `http://`, `socks4://` or `socks5://`";
const PORT: &str = "the port has to be a number from 1 to 65535";
const HOST: &str = "the host has to be a name (letters, digits, `.`, `-`, `_`) or an IPv4 address";
const HOST_PORT: &str = "the proxy needs a host and a port, `host:port`";
const LOGIN: &str = "the user name or the password has a character that cannot be sent";

/// Where a proxy is and what signs in to it.
#[derive(Clone, PartialEq, Eq)]
pub struct ProxyAddress {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

/// Without the password: debug output ends in logs.
impl fmt::Debug for ProxyAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (host, port) = (&self.host, self.port);
        write!(f, "ProxyAddress({}://{host}:{port})", scheme(self.kind))
    }
}

pub fn scheme(kind: ProxyKind) -> &'static str {
    match kind {
        ProxyKind::Http => "http",
        ProxyKind::Socks4 => "socks4",
        ProxyKind::Socks5 => "socks5",
    }
}

/// The kind a URL names by its scheme.
pub(super) fn kind_of(name: &str) -> Result<ProxyKind, String> {
    let name = name.to_ascii_lowercase();
    let near = |kind: &str| format!("`{name}://` is written `{kind}://` here");
    match name.as_str() {
        "http" => Ok(ProxyKind::Http),
        "socks4" => Ok(ProxyKind::Socks4),
        "socks5" => Ok(ProxyKind::Socks5),
        "https" => Err(HTTPS.into()),
        "socks5h" | "socks" => Err(near("socks5")),
        "socks4a" => Err(near("socks4")),
        _ => Err(SCHEME.into()),
    }
}

/// `host:port`.
pub(super) fn host_and_port(text: &str) -> Result<(String, u16), String> {
    if text.contains('[') || text.contains("::") {
        return Err(IPV6.into());
    }
    let (host, port) = text.rsplit_once(':').ok_or(HOST_PORT)?;
    if host.contains(':') {
        let v6 = text.parse::<std::net::Ipv6Addr>().is_ok()
            || host.parse::<std::net::Ipv6Addr>().is_ok();
        return Err(if v6 { IPV6 } else { HOST_PORT }.into());
    }
    let digits = !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());
    let port = port.parse::<u16>().ok().filter(|port| digits && *port > 0);
    let port = port.ok_or(PORT)?;
    let known = |byte: u8| byte.is_ascii_alphanumeric() || b".-_".contains(&byte);
    if host.is_empty() || host.len() > MAX_HOST || !host.bytes().all(known) {
        return Err(HOST.into());
    }
    Ok((host.to_ascii_lowercase(), port))
}

impl ProxyAddress {
    /// The address of its parts, with user and password as they are.
    pub(super) fn of(
        kind: ProxyKind,
        (host, port): (String, u16),
        login: Option<(String, Option<String>)>,
    ) -> Result<ProxyAddress, String> {
        let (username, password) = match login {
            Some((username, password)) => (Some(username), password),
            None => (None, None),
        };
        for part in [&username, &password].into_iter().flatten() {
            if part.chars().any(char::is_control) {
                return Err(LOGIN.into());
            }
            let most = match kind {
                ProxyKind::Socks5 => MAX_LOGIN_SOCKS5,
                _ => MAX_LOGIN,
            };
            if part.len() > most {
                let message = format!("the user name and the password have at most {most} bytes");
                return Err(message);
            }
        }
        if username.as_deref() == Some("") {
            // `:@` and `@` name nobody; a password alone is one in a wrong place.
            return match password.as_deref() {
                None | Some("") => ProxyAddress::of(kind, (host, port), None),
                Some(_) => Err("the password needs a user name before it, `user:password@`".into()),
            };
        }
        Ok(ProxyAddress {
            kind,
            host,
            port,
            username,
            password: password.filter(|password| !password.is_empty()),
        })
    }

    /// Reads `kind://[user:password@]host:port` with user and password percent-encoded.
    pub fn from_url(url: &ProxyUrl) -> Result<ProxyAddress, String> {
        let (name, rest) = url.0.split_once("://").ok_or(SCHEME)?;
        let kind = kind_of(name)?;
        let (login, address) = match rest.rsplit_once('@') {
            Some((login, address)) => (Some(login), address),
            None => (None, rest),
        };
        let address = host_and_port(address)?;
        let decoded = |text: &str| {
            let message = "write `%` in a user name or a password as `%25`, and other special characters likewise";
            decode(text).ok_or(message)
        };
        let login = match login.map(|login| login.split_once(':').ok_or(login)) {
            None => None,
            Some(Ok((user, password))) => Some((decoded(user)?, Some(decoded(password)?))),
            Some(Err(user)) => Some((decoded(user)?, None)),
        };
        ProxyAddress::of(kind, address, login)
    }

    /// The URL with its password, for `luz-net`.
    pub fn url(&self) -> String {
        let mut url = format!("{}://", scheme(self.kind));
        if let Some(user) = &self.username {
            url.push_str(&encode(user));
            if let Some(password) = &self.password {
                url.push(':');
                url.push_str(&encode(password));
            }
            url.push('@');
        }
        let _ = write!(url, "{}:{}", self.host, self.port);
        url
    }

    /// As LVMP `net.proxy.set` takes it.
    pub fn upstream(&self) -> Upstream {
        Upstream {
            kind: self.kind,
            host: self.host.clone(),
            port: self.port,
            username: self.username.clone(),
            password: self.password.clone(),
        }
    }
}

/// Percent-encodes everything but letters, digits and `-._~`.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Undoes percent-encoding; `None`: a `%` without two hexadecimal digits, or not UTF-8.
pub(super) fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        if byte != b'%' {
            bytes.push(byte);
            rest = after;
            continue;
        }
        let digit = |at: usize| char::from(*after.get(at)?).to_digit(16);
        bytes.push(u8::try_from(digit(0)? * 16 + digit(1)?).ok()?);
        rest = &after[2..];
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(url: &str) -> Result<ProxyAddress, String> {
        ProxyAddress::from_url(&ProxyUrl(url.into()))
    }

    #[test]
    fn a_url_is_read_and_written_with_its_login_encoded() {
        let address = read("socks5://a%20b:p%40ss%3Aw%25@Proxy.Example:1080").unwrap();
        assert_eq!(
            (address.username.as_deref(), address.password.as_deref()),
            (Some("a b"), Some("p@ss:w%"))
        );
        assert_eq!(
            address.url(),
            "socks5://a%20b:p%40ss%3Aw%25@proxy.example:1080"
        );
        assert_eq!(read(&address.url()), Ok(address));
        for same in ["http://192.0.2.1:80", "socks4://user@h:1"] {
            assert_eq!(read(same).unwrap().url(), same);
        }
        assert_eq!(read("http://@h:1").unwrap().url(), "http://h:1");
        assert_eq!(read("http://u:@h:1").unwrap().password, None);
    }

    #[test]
    fn what_is_wrong_is_said_without_what_was_given() {
        let cases = [
            ("https://u:secret@h:1", "nearly always `http://`"),
            ("socks5h://u:secret@h:1", "written `socks5://`"),
            ("ftp://u:secret@h:1", "begins with"),
            ("u:secret@h:1", "begins with"),
            ("http://u:secret@h", "host and a port"),
            ("http://u:secret@h:0", "1 to 65535"),
            ("http://u:secret@h:+80", "1 to 65535"),
            ("http://u:secret@h:70000", "1 to 65535"),
            ("http://u:secret@:80", "the host"),
            ("http://u:secret@h/x:80", "the host"),
            ("http://u:secret@[2001:db8::1]:80", "IPv6"),
            ("http://u:secret@2001:db8:0:0:0:0:0:1:80", "IPv6"),
            ("http://u:secret%zz@h:1", "`%25`"),
            ("http://u:secret%0d%0a@h:1", "cannot be sent"),
            ("http://:secret@h:1", "needs a user name"),
        ];
        for (url, words) in cases {
            let refused = read(url).unwrap_err();
            assert!(
                refused.contains(words) && !refused.contains("secret"),
                "{url}: {refused}"
            );
        }
        let long = "x".repeat(300);
        assert!(read(&format!("http://u:{long}@h:1")).is_ok());
        assert!(read(&format!("socks5://u:{long}@h:1")).is_err());
    }

    #[test]
    fn debug_output_has_no_password() {
        let text = format!("{:?}", read("http://user:secret@h:1").unwrap());
        assert_eq!(text, "ProxyAddress(http://h:1)");
    }
}
