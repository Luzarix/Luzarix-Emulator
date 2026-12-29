// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The lines of `proxies.import`, as people get them from providers: `kind://[user:password@]host:port`, `host:port`,
//! `host:port:user:password`, `user:password@host:port`. User and password stand there as they are; only in a line with
//! `kind://` are they percent-encoded when all their `%` say so, as in the URLs other programs write.

use luz_control::protocol::types::net::ProxyKind;

use super::address::{IPV6, ProxyAddress, decode, host_and_port, kind_of};

const FORMS: &str = "write a proxy as `kind://user:password@host:port`, `host:port`, `host:port:user:password` or \
                     `user:password@host:port`";

const ORDER: &str = "the address comes first in this form, `host:port:user:password`; or write \
                     `user:password@host:port`";

type Login = Option<(String, Option<String>)>;

/// The lines with something in them, by number from 1; what is wrong with one is said without the line itself.
pub fn read(text: &str, kind: ProxyKind) -> Vec<(u32, Result<ProxyAddress, String>)> {
    let lines = text.trim_start_matches('\u{feff}').lines().enumerate();
    lines
        .map(|(index, line)| (index as u32 + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .map(|(number, line)| (number, read_line(line, kind)))
        .collect()
}

fn read_line(line: &str, kind: ProxyKind) -> Result<ProxyAddress, String> {
    if let Some((scheme, rest)) = line.split_once("://") {
        let kind = kind_of(scheme)?;
        // As a browser copies it.
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let (login, address) = match rest.rsplit_once('@') {
            Some((login, address)) => (pair(login, true), host_and_port(address)?),
            None => named(rest)?,
        };
        return ProxyAddress::of(kind, address, login);
    }
    let (login, address) = match line.rsplit_once('@') {
        Some((login, address)) if !begins_with_address(line) => {
            (pair(login, false), host_and_port(address)?)
        }
        _ => named(line)?,
    };
    ProxyAddress::of(kind, address, login)
}

/// Whether the line is `host:port:user:password` although its password has an `@`.
fn begins_with_address(line: &str) -> bool {
    let mut parts = line.splitn(4, ':');
    let (host, port) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    host.contains('.')
        && !host.contains('@')
        && port.parse::<u16>().is_ok_and(|port| port > 0)
        && parts.count() == 2
}

/// `host:port` or `host:port:user:password`.
fn named(text: &str) -> Result<(Login, (String, u16)), String> {
    let parts: Vec<&str> = text.splitn(4, ':').collect();
    match parts[..] {
        _ if text.starts_with('[') => host_and_port(text).map(|address| (None, address)),
        [_, _] => Ok((None, host_and_port(text)?)),
        [host, port, user, password] => {
            let address = host_and_port(&format!("{host}:{port}"))
                .map_err(|refused| other_order(text, user, password).unwrap_or(refused))?;
            Ok((Some((user.into(), Some(password.into()))), address))
        }
        _ => Err(FORMS.into()),
    }
}

/// What four parts are when the first two are no address.
fn other_order(text: &str, third: &str, last: &str) -> Option<String> {
    if host_and_port(&format!("{third}:{last}")).is_ok() {
        return Some(ORDER.into());
    }
    // An IPv6 address without brackets has colons enough for this form.
    host_and_port(text).err().filter(|why| why == IPV6)
}

/// `user:password` or `user`.
fn pair(login: &str, encoded: bool) -> Login {
    let read = |text: &str| {
        let decoded = encoded.then(|| decode(text)).flatten();
        decoded.unwrap_or_else(|| text.into())
    };
    Some(match login.split_once(':') {
        Some((user, password)) => (read(user), Some(read(password))),
        None => (read(login), None),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(text: &str) -> Vec<(u32, String)> {
        read(text, ProxyKind::Socks5)
            .into_iter()
            .map(|(number, read)| (number, read.map_or_else(|why| why, |address| address.url())))
            .collect()
    }

    #[test]
    fn each_form_with_a_raw_login() {
        let text = "\u{feff}# proxies\r\n\r\n  gate.example:1080  \n192.0.2.1:8080:user:p:a%s@s\n\
                    us er:p@ss/w0rd#1@192.0.2.2:3128\nHTTP://user:p%40ss@192.0.2.3:80/\n\
                    http://user:100%@192.0.2.4:80\nsocks4://192.0.2.5:9:me:pw\nuser:1234:x@localhost:90";
        let expected = [
            (3, "socks5://gate.example:1080"),
            (4, "socks5://user:p%3Aa%25s%40s@192.0.2.1:8080"),
            (5, "socks5://us%20er:p%40ss%2Fw0rd%231@192.0.2.2:3128"),
            (6, "http://user:p%40ss@192.0.2.3:80"),
            (7, "http://user:100%25@192.0.2.4:80"),
            (8, "socks4://me:pw@192.0.2.5:9"),
            (9, "socks5://user:1234%3Ax@localhost:90"),
        ];
        assert_eq!(urls(text), expected.map(|(n, url)| (n, url.to_string())));
    }

    #[test]
    fn a_line_that_is_none_says_why_without_itself() {
        let cases = [
            ("secret", "write a proxy as"),
            ("192.0.2.1:80:secret", "write a proxy as"),
            ("user:secret:192.0.2.1:80", "comes first"),
            ("user:secret:secret:x", "1 to 65535"),
            ("user:secret@192.0.2.1", "host and a port"),
            ("192.0.2.1:99999:user:secret", "1 to 65535"),
            ("https://user:secret@h:1", "nearly always `http://`"),
            ("vmess://secret", "begins with"),
            ("[2001:db8::1]:80", "IPv6"),
            ("2001:db8::1:80:user:secret", "IPv6"),
            ("socks5://secret", "write a proxy as"),
        ];
        for (line, words) in cases {
            let [(1, refused)] = &urls(line)[..] else {
                panic!("{line}")
            };
            assert!(
                refused.contains(words) && !refused.contains("secret"),
                "{line}: {refused}"
            );
        }
    }
}
