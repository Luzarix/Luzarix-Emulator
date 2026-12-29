// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Values the service knows to be secret: the parts of the proxies, those of its list too. A log can show them without anything beside
//! them that tells what they are ("dial tcp 203.0.113.7:1080: refused").

use std::collections::BTreeSet;
use std::sync::LazyLock;

use memchr::memmem::Finder;
use regex::{Captures, Regex};

use crate::rules::{HIDDEN, compiled};

/// Shorter passwords are hidden only where something says what they are: every "1" of a log would go.
const SHORTEST_PASSWORD: usize = 4;

/// An IP address with a port. One pass for the ports of all proxies: a list can hold thousands.
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"\b(\d{1,3}(?:\.\d{1,3}){3}|\[[0-9a-f:]+\]):(\d{1,5})\b"));

#[derive(Default)]
pub(crate) struct Known {
    values: BTreeSet<String>,
    /// Ports of the proxies: a proxy that is known by its name is logged by the address behind it.
    ports: BTreeSet<u16>,
}

impl Known {
    /// `scheme://[user[:password]@]host[:port]`, or `host[:port]`.
    pub(crate) fn proxy(&mut self, url: &str) {
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        // Written the wrong way, `host:port:user:password`, it is as secret.
        if let [host, port, name, password] = rest.splitn(4, ':').collect::<Vec<_>>()[..]
            && let Ok(port) = port.parse()
            && !host.contains(['@', '['])
        {
            self.user(name);
            self.password(password);
            return self.host(host, Some(port));
        }
        // Up to the last `@`: a password can hold one, and a `/`, itself.
        let (user, address) = rest.rsplit_once('@').unwrap_or(("", rest));
        let address = address.split(['/', '?', '#']).next().unwrap_or_default();
        let (name, password) = user.split_once(':').unwrap_or((user, ""));
        self.user(name);
        self.password(password);
        match address.rsplit_once(':') {
            Some((host, port)) if port.parse::<u16>().is_ok() => self.host(host, port.parse().ok()),
            _ => self.host(address, None),
        }
    }

    pub(crate) fn host(&mut self, host: &str, port: Option<u16>) {
        let host = host.trim_matches(['[', ']']);
        let here = host.eq_ignore_ascii_case("localhost") || host.starts_with("127.");
        if host.len() > 2 && !here && host != "::1" {
            self.values.insert(host.to_string());
            self.values.insert(host.to_lowercase());
        }
        self.ports.extend(port);
    }

    /// A name like `admin` is a word of every log; one like `customer-71-zone` is not.
    pub(crate) fn user(&mut self, name: &str) {
        let digits = name.chars().any(|c| c.is_ascii_digit());
        if name.len() >= 8 || name.len() >= 5 && digits {
            self.value(name);
        }
    }

    pub(crate) fn password(&mut self, password: &str) {
        if password.len() >= SHORTEST_PASSWORD {
            self.value(password);
        }
    }

    /// The value, also as it is without the percent signs of a URL.
    pub(crate) fn value(&mut self, value: &str) {
        self.values.insert(value.to_string());
        self.values.insert(decoded(value));
    }

    pub(crate) fn hide(&self, mut text: String) -> String {
        // The longest first: one value can be a part of another.
        let mut values: Vec<&String> = self.values.iter().collect();
        values.sort_by_key(|value| std::cmp::Reverse(value.len()));
        for value in values {
            text = without(text, value);
        }
        if self.ports.is_empty() {
            return text;
        }
        let hide = |found: &Captures| {
            let of_a_proxy = found[2]
                .parse()
                .is_ok_and(|port| self.ports.contains(&port));
            if !of_a_proxy || found[1].starts_with("127.") {
                found[0].to_string()
            } else {
                HIDDEN.to_string()
            }
        };
        ADDRESS.replace_all(&text, hide).into_owned()
    }
}

/// `text` with every `value` hidden that is not a part of a longer word.
fn without(text: String, value: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let (first, last) = (value.chars().next(), value.chars().next_back());
    let mut out: Option<String> = None;
    let (mut copied, mut from) = (0, 0);
    let finder = Finder::new(value);
    while let Some(at) = finder.find(&text.as_bytes()[from..]).map(|at| at + from) {
        let end = at + value.len();
        let before = text[..at].chars().next_back();
        let after = text[end..].chars().next();
        from = end;
        if word(first) && word(before) || word(last) && word(after) {
            continue;
        }
        let out = out.get_or_insert_with(|| String::with_capacity(text.len()));
        out.push_str(&text[copied..at]);
        out.push_str(HIDDEN);
        copied = end;
    }
    match out {
        Some(mut out) => {
            out.push_str(&text[copied..]);
            out
        }
        None => text,
    }
}

/// `value` with its `%40` as `@`.
fn decoded(value: &str) -> String {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let code = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|code| std::str::from_utf8(code).ok())
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        match code {
            Some(code) => {
                bytes.push(code);
                rest = &tail[2..];
            }
            None => {
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| value.to_string())
}
