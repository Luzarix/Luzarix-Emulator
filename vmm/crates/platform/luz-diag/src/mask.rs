// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a bundle does not show (ADR 0045): the proxies of a device, tokens, passwords, the name of the user's folder.
//! Everything written into a bundle goes through one [`Mask`]; it is told the values that are known before.

use std::path::Path;

use serde_json::Value;

use crate::known::Known;
use crate::rules::{self, HIDDEN, Rule};

/// How the runtime and its network process name a proxy in their logs.
const LOGGED: &[&str] = &["upstream ", "upstream: "];
/// Members that hold a proxy, as a URL or as `{host, port, username, password}`.
const PROXIES: &[&str] = &["proxy", "upstream"];
/// `number`: the phone number of the SIM.
const SECRETS: &[&str] = &["password", "token", "secret", "username", "number"];

pub struct Mask {
    rules: Vec<Rule>,
    known: Known,
}

impl Mask {
    /// `home`: the folder of the user whose service this is.
    pub fn new(home: Option<&Path>) -> Mask {
        Mask {
            rules: rules::all(home),
            known: Known::default(),
        }
    }

    /// Remembers a proxy of the service's list: a device goes through it without a document that has its address.
    pub fn proxy(&mut self, url: &str) {
        self.known.proxy(url);
    }

    /// Remembers the proxies in a document (the configuration, the network's state).
    pub fn learn(&mut self, document: &Value) {
        match document {
            Value::Object(members) => {
                for (name, member) in members {
                    if PROXIES.contains(&name.as_str()) {
                        self.learn_proxy(member);
                    }
                    self.learn(member);
                }
            }
            Value::Array(items) => items.iter().for_each(|item| self.learn(item)),
            _ => {}
        }
    }

    fn learn_proxy(&mut self, proxy: &Value) {
        if let Some(url) = proxy.as_str() {
            // `direct` is none.
            if url.contains("://") {
                self.known.proxy(url);
            }
            return;
        }
        let text = |name: &str| proxy[name].as_str().unwrap_or_default();
        let port = proxy["port"]
            .as_u64()
            .and_then(|port| u16::try_from(port).ok());
        self.known.host(text("host"), port);
        self.known.user(text("username"));
        self.known.password(text("password"));
    }

    /// Remembers the proxies a log of the runtime names: one that was set while the device ran is in no document.
    pub fn learn_log(&mut self, log: &str) {
        for mark in LOGGED {
            for (at, _) in log.match_indices(mark) {
                let word = log[at + mark.len()..]
                    .split(|c: char| c.is_whitespace() || "\"\\,;".contains(c))
                    .next()
                    .unwrap_or_default();
                if word.contains("://") {
                    self.known.proxy(word);
                }
            }
        }
    }

    /// The text as the bundle shows it.
    pub fn text(&self, text: String) -> String {
        // The known values first: a rule that hides a part of one would leave the rest unknown.
        let text = self.known.hide(text);
        self.rules.iter().fold(text, |text, rule| rule.apply(text))
    }

    /// The document as the bundle shows it: here the names of the members say what is secret.
    pub fn document(&self, document: &mut Value) {
        match document {
            Value::Object(members) => {
                for (name, member) in members.iter_mut() {
                    if PROXIES.contains(&name.as_str()) {
                        hide_proxy(member);
                    } else if SECRETS.contains(&name.as_str()) && !member.is_null() {
                        *member = HIDDEN.into();
                    }
                    self.document(member);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.document(item)),
            Value::String(text) => *text = self.text(std::mem::take(text)),
            _ => {}
        }
    }
}

/// Only the kind of the proxy stays.
fn hide_proxy(proxy: &mut Value) {
    match proxy {
        Value::String(url) => {
            if let Some((kind, _)) = url.split_once("://") {
                *url = format!("{kind}://{HIDDEN}");
            }
        }
        Value::Object(members) => {
            for name in ["host", "port"] {
                if let Some(member) = members.get_mut(name) {
                    *member = HIDDEN.into();
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "mask_tests.rs"]
mod tests;
