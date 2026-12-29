// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a client below `manage` does not read in answers, errors and events (ADR 0044): the user name and the password of
//! a proxy, folders of this computer, the address of a stream beyond its server.

use luz_api::protocol::{Call, Outcome};
use luz_stream::origin;
use serde_json::Value;

use super::Remote;

/// LVMP answers that come out of Android as they are: a path or an address in them is the device's own.
const FROM_ANDROID: &[&str] = &[
    "agent.ui.tree",
    "agent.clipboard.get",
    "agent.package.files",
    "agent.package.read",
];
/// Takes the place of what was left out inside a text.
const LEFT_OUT: &str = "…";
/// How a folder begins, besides `C:\`: shares and pipes of Windows, home folders elsewhere.
const FOLDERS: [&str; 3] = [r"\\", "/Users/", "/home/"];

/// The kind of an answer, taken from its call before the call is run.
pub(crate) struct Subject {
    method: &'static str,
    from_android: bool,
}

impl Subject {
    pub(crate) fn of(call: &Call) -> Subject {
        Subject {
            method: call.name(),
            from_android: matches!(call, Call::DeviceCall(params)
                if FROM_ANDROID.contains(&params.method.as_str())),
        }
    }
}

impl Remote {
    /// The outcome as its token may read it.
    pub(crate) fn shown(&self, subject: &Subject, mut outcome: Outcome) -> Outcome {
        if self.manages() {
            return outcome;
        }
        match &mut outcome {
            Outcome::Error(error) => {
                error.message = clean(&error.message);
                error.data.detail = error.data.detail.as_deref().map(clean);
            }
            Outcome::Result(_) if subject.from_android => {}
            Outcome::Result(result) => {
                match subject.method {
                    "service.info" => empty(result, &["data_dir", "images_dir"]),
                    "runtime.list" => {
                        each(&mut result["runtimes"], |runtime| empty(runtime, &["path"]));
                        // Absent without a pack, and stays so.
                        if let Some(in_use) = result.get_mut("in_use") {
                            empty(in_use, &["path"]);
                        }
                    }
                    "stream.list" => each(&mut result["streams"], stream),
                    _ => {}
                }
                clean_all(result);
            }
        }
        outcome
    }

    /// The payload of `event` as its token may read it; `false`: it is not for this client.
    pub(crate) fn event(&self, event: &str, payload: &mut Value) -> bool {
        if !self.has_event(event) {
            return false;
        }
        let device = payload["device"].as_str().or(payload["id"].as_str());
        let about_device = event.starts_with("device.") || event.starts_with("stream.");
        if about_device && !device.is_some_and(|device| self.sees(device)) {
            return false;
        }
        if !self.manages() {
            if event == "stream.state" {
                stream(payload);
            }
            clean_all(payload);
        }
        true
    }
}

fn each(list: &mut Value, change: impl FnMut(&mut Value)) {
    list.as_array_mut().into_iter().flatten().for_each(change);
}

/// Empties the members that name folders.
fn empty(object: &mut Value, members: &[&str]) {
    for member in members {
        if let Some(value) = object.get_mut(member) {
            *value = "".into();
        }
    }
}

/// The path of a stream's address often is the media server's secret, and an error can repeat it.
fn stream(info: &mut Value) {
    let Some(url) = info["url"].as_str().map(String::from) else {
        return;
    };
    let server = origin(&url);
    for text in ["error", "sound_error"] {
        if let Some(error) = info[text].as_str() {
            info[text] = error.replace(&url, &server).into();
        }
    }
    info["url"] = server.into();
}

/// Every text in `value`.
fn clean_all(value: &mut Value) {
    match value {
        Value::String(text) => *text = clean(text),
        Value::Array(items) => items.iter_mut().for_each(clean_all),
        Value::Object(members) => {
            for (name, member) in members {
                match member {
                    Value::String(address) if name == "proxy" => *address = proxy(address),
                    _ => clean_all(member),
                }
            }
        }
        _ => {}
    }
}

/// A proxy as `scheme://host:port`. What does not look like that is left out: it could be a password in a wrong place.
fn proxy(address: &str) -> String {
    let (scheme, rest) = address.split_once("://").unwrap_or((LEFT_OUT, address));
    let server = rest.rsplit('@').next().unwrap_or_default();
    let plain = server.rsplit_once(':').is_some_and(|(host, port)| {
        let host = host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .unwrap_or(host);
        let v6 = host.parse::<std::net::Ipv6Addr>().is_ok();
        let name = !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_alphanumeric() || "-._".contains(c));
        (v6 || name) && !port.is_empty() && port.bytes().all(|c| c.is_ascii_digit())
    });
    format!("{scheme}://{}", if plain { server } else { LEFT_OUT })
}

/// `text` without the user and the password of an address in it, and without folders of this computer.
fn clean(text: &str) -> String {
    without_folders(&without_users(text))
}

/// `socks5://user:password@host:1080` → `socks5://host:1080`.
fn without_users(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        out.push_str(before);
        let word = after.find(char::is_whitespace).unwrap_or(after.len());
        // Up to the last one: a password can hold an `@` itself.
        rest = after[..word]
            .rfind('@')
            .map_or(after, |user| &after[user + 1..]);
    }
    out + rest
}

/// A folder goes up to the end of its part of the sentence: names of folders have spaces.
fn without_folders(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = folder(rest, out.chars().next_back()) {
        out.push_str(&rest[..at]);
        out.push_str(LEFT_OUT);
        // Not in `C:` itself.
        let path = &rest[at + 2..];
        let end = ["\"", "'", "`", "\n", "<", ">", "|", ": ", ", ", "; ", " ("]
            .iter()
            .filter_map(|stop| path.find(stop))
            .min();
        rest = &path[end.unwrap_or(path.len())..];
    }
    out + rest
}

/// Where the first folder of `text` begins; `before` is the character in front of `text`.
fn folder(text: &str, before: Option<char>) -> Option<usize> {
    let mut before = before;
    for (at, c) in text.char_indices() {
        let begins = !before.is_some_and(char::is_alphanumeric);
        let here = &text[at..];
        let drive = c.is_ascii_alphabetic()
            && here[1..].starts_with(':')
            && here[2..].starts_with(['\\', '/']);
        if begins && (drive || FOLDERS.iter().any(|start| here.starts_with(start))) {
            return Some(at);
        }
        before = Some(c);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_keeps_its_server_only() {
        for (address, shown) in [
            (
                "socks5://user:pw@proxy.example:1080",
                "socks5://proxy.example:1080",
            ),
            ("http://192.0.2.1:3128", "http://192.0.2.1:3128"),
            (
                "socks5://user:p@ss/w0rd@192.0.2.1:1080",
                "socks5://192.0.2.1:1080",
            ),
            (
                "socks5://user:pw@[2001:db8::1]:1080",
                "socks5://[2001:db8::1]:1080",
            ),
            // Not what the configuration asks for, and maybe a password.
            ("192.0.2.1:1080:user:pw", "…://…"),
            ("socks5://192.0.2.1:1080:user:pw", "socks5://…"),
            ("socks5://user:pw", "socks5://…"),
        ] {
            assert_eq!(proxy(address), shown, "{address}");
        }
    }

    #[test]
    fn texts_lose_folders_and_users() {
        for (text, shown) in [
            (
                r"no device runtime (luzvm) at C:\Users\user\my files\luzvm.exe",
                "no device runtime (luzvm) at …",
            ),
            (r"D:/data/images: access denied", "…: access denied"),
            (
                r#"cannot open "\\?\C:\Users\jo\a b.wav" (5)"#,
                r#"cannot open "…" (5)"#,
            ),
            (r"C:\a, C:\b", "…, …"),
            ("/Users/jo/Library/x: no", "…: no"),
            (
                "the proxy socks5://jo:p@w@192.0.2.1:1080 refused",
                "the proxy socks5://192.0.2.1:1080 refused",
            ),
            ("http://a:b@c/ and http://d:e@f/", "http://c/ and http://f/"),
            // Nothing to leave out.
            ("https://media.example/whip", "https://media.example/whip"),
            (
                "ANR in com.example: Input dispatching timed out",
                "ANR in com.example: Input dispatching timed out",
            ),
            ("Диск: 5 ГБ, 17:40", "Диск: 5 ГБ, 17:40"),
            ("", ""),
        ] {
            assert_eq!(clean(text), shown, "{text}");
        }
    }

    #[test]
    fn a_stream_shows_its_server_only() {
        let url = "https://live.example/secret/publish";
        let error = format!("WHIP offer: {url}: 404");
        let mut info = serde_json::json!({ "url": url, "error": error, "sound_error": error });
        stream(&mut info);
        assert_eq!(info["url"], "https://live.example");
        for text in ["error", "sound_error"] {
            assert_eq!(info[text], "WHIP offer: https://live.example: 404");
        }
    }
}
