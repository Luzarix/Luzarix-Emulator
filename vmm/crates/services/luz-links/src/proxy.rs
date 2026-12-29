// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Upstream proxy URLs of LVMP `net.proxy.set` for `luz-net`, and their form for logs (no password).

use std::fmt;

use serde_json::Value;

const KINDS: [&str; 3] = ["http", "socks4", "socks5"];

/// The upstream of `net.proxy.set` lacks a kind, a host or a valid port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyError;

impl fmt::Display for ProxyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("upstream needs kind (http, socks4, socks5), host and port")
    }
}

impl std::error::Error for ProxyError {}

/// Python's `str()` of a JSON member: text as is, `None` / `True` / numbers as Python writes them.
fn text(value: Option<&Value>) -> String {
    match value {
        None => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) => "None".to_string(),
        Some(Value::Bool(true)) => "True".to_string(),
        Some(Value::Bool(false)) => "False".to_string(),
        Some(other) => other.to_string(),
    }
}

/// Percent-encoding of everything but `A-Z a-z 0-9 _ . - ~` (Python's `quote(text, safe="")`).
fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-' | b'~') {
            quoted.push(char::from(byte));
        } else {
            quoted.push_str(&format!("%{byte:02X}"));
        }
    }
    quoted
}

fn port(value: Option<&Value>) -> Result<i64, ProxyError> {
    match value {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|n| n as i64))
            .ok_or(ProxyError),
        Some(Value::String(text)) if text.is_empty() => Ok(0),
        Some(Value::String(text)) => text.trim().parse().map_err(|_| ProxyError),
        Some(Value::Bool(flag)) => Ok(i64::from(*flag)),
        Some(_) => Err(ProxyError),
    }
}

/// LVMP's upstream (`{kind, host, port, username?, password?}`) as `luz-net`'s URL; `""` for none (direct).
pub fn proxy_url(upstream: Option<&Value>) -> Result<String, ProxyError> {
    let Some(Value::Object(upstream)) = upstream else {
        return match upstream {
            None | Some(Value::Null) => Ok(String::new()),
            Some(_) => Err(ProxyError),
        };
    };
    if upstream.is_empty() {
        return Ok(String::new());
    }
    let kind = text(upstream.get("kind"));
    let host = text(upstream.get("host"));
    let port = port(upstream.get("port"))?;
    if !KINDS.contains(&kind.as_str()) || host.is_empty() || !(1..65536).contains(&port) {
        return Err(ProxyError);
    }
    let mut credentials = String::new();
    let user = upstream.get("username");
    if user.is_some_and(|user| !matches!(user, Value::Null | Value::Bool(false)) && user != "") {
        credentials = quote(&text(user));
        if let Some(password) = upstream
            .get("password")
            .filter(|password| !password.is_null())
        {
            credentials.push(':');
            credentials.push_str(&quote(&text(Some(password))));
        }
        credentials.push('@');
    }
    Ok(format!("{kind}://{credentials}{host}:{port}"))
}

/// A proxy URL for logs: no password.
pub fn redacted(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    match rest.rsplit_once('@') {
        None => url.to_string(),
        Some((credentials, address)) => {
            let user = credentials.split(':').next().unwrap_or("");
            format!("{scheme}://{user}@{address}")
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn proxy_urls_from_lvmp() {
        assert_eq!(proxy_url(None).unwrap(), "");
        assert_eq!(proxy_url(Some(&json!(null))).unwrap(), "");
        let socks = json!({"kind": "socks5", "host": "10.1.2.3", "port": 1080});
        assert_eq!(proxy_url(Some(&socks)).unwrap(), "socks5://10.1.2.3:1080");
        let http = json!({"kind": "http", "host": "proxy.example", "port": 3128, "username": "a b",
                          "password": "p@ss:word"});
        let url = proxy_url(Some(&http)).unwrap();
        assert_eq!(url, "http://a%20b:p%40ss%3Aword@proxy.example:3128");
        assert_eq!(redacted(&url), "http://a%20b@proxy.example:3128");
        for bad in [
            json!({"kind": "ftp", "host": "h", "port": 1}),
            json!({"kind": "socks4", "host": "", "port": 1}),
            json!({"kind": "socks4", "host": "h", "port": 70000}),
        ] {
            assert_eq!(proxy_url(Some(&bad)), Err(ProxyError));
        }
        let user_only = json!({"kind": "socks5", "host": "h", "port": 1, "username": "ü"});
        assert_eq!(proxy_url(Some(&user_only)).unwrap(), "socks5://%C3%BC@h:1");
        assert_eq!(redacted("socks5://127.0.0.1:9"), "socks5://127.0.0.1:9");
    }
}
