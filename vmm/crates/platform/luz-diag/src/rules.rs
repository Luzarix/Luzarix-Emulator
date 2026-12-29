// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The patterns of secrets a log can hold although nobody told us their values: addresses of proxies, bearer tokens,
//! passwords with their name beside them, the user's folder. None of them reaches over the end of a line.

use std::path::Path;

use regex::{Captures, Regex};

pub(crate) const HIDDEN: &str = "***";
pub(crate) const HOME: &str = "%USERPROFILE%";

/// The host and port of a URL.
const ADDRESS: &str = r#"(?:\[[0-9A-Fa-f:.%]+\](?::\d+)?|[^\s/"'<>,;\\)\]}]+)"#;
/// A value after its name, in quotes (escaped ones too) or up to where it ends.
const VALUE: &str = r#"(\\?"[^"\r\n]*"|'[^'\r\n]*'|[^\s"',;&)\]}]+)"#;
/// Between a name and its value: `=`, `: `, `":"`.
const IS: &str = r#"\\?["']?[ \t]*[=:][ \t]*"#;
/// The folder of a user: up to the next separator (names hold spaces), else a word.
const USER: &str = r#"(?:[^\\/"<>|:*?\r\n]{1,64}(?<end>[\\/])|[^\\/\s"'<>|:*?,;)]+)"#;

type Replace = fn(&Captures) -> String;

/// One kind of secret and what stands in its place.
pub(crate) struct Rule {
    pattern: Regex,
    replace: Replace,
}

fn rule(pattern: &str, replace: Replace) -> Rule {
    Rule {
        pattern: compiled(pattern),
        replace,
    }
}

/// The patterns are constants or built from escaped text: a wrong one is a mistake in this file, which its tests find.
pub(crate) fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

impl Rule {
    pub(crate) fn apply(&self, text: String) -> String {
        // Most logs have nothing to hide: the text is copied only when something is found.
        if !self.pattern.is_match(&text) {
            return text;
        }
        self.pattern
            .replace_all(&text, |found: &Captures| (self.replace)(found))
            .into_owned()
    }
}

/// Every rule, in the order they are applied; `home` is the user's folder.
pub(crate) fn all(home: Option<&Path>) -> Vec<Rule> {
    let after_name = |found: &Captures| format!("{}{HIDDEN}", &found[1]);
    let mut rules = vec![
        // A URL with a name or a password in it, whatever it is for; up to the last `@`: a password can hold one itself.
        rule(
            &format!(r#"(?i)\b([a-z][a-z0-9+.-]{{1,15}}://)[^\s"'<>\\]+@{ADDRESS}"#),
            after_name,
        ),
        // A proxy without them: its address says where the user's traffic goes.
        rule(
            &format!(r"(?i)\b(socks(?:4a?|5h?)?://){ADDRESS}"),
            after_name,
        ),
        rule(
            &format!(r"(?i)\b((?:upstream|proxy)\b[^\r\n]{{0,24}}?https?://){ADDRESS}"),
            after_name,
        ),
        rule(
            &format!(
                r#"(?i)\b(authorization{IS}\\?["']?)(?:(?:basic|bearer|digest|token)[ \t]+)?[^\s"',;\\]+"#
            ),
            after_name,
        ),
        rule(r"(?i)\b(bearer[ \t]+)([a-z0-9._~+/=-]{8,})", |found| {
            if random(&found[2], 8) {
                format!("{}{HIDDEN}", &found[1])
            } else {
                found[0].to_string()
            }
        }),
        rule(
            r#"(?i)\b((?:set-)?cookie:[ \t]*)[^\s=;"']+=[^\r\n"']+"#,
            after_name,
        ),
        // Tokens that are known by their form: of this service, JSON web tokens, Google's.
        rule(
            r"\b(?:luz_[0-9a-f]{32,}|eyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]*|ya29\.[\w-]{10,})",
            |_| HIDDEN.to_string(),
        ),
        rule(
            // Not `ta::secret: `, the module of a program.
            &format!(
                r#"(?im)((?:password|passwd|passphrase|(?:^|[_"' -])secret|api[_-]?key){IS}){VALUE}"#
            ),
            |found| {
                if ["None", "null", "true", "false"].contains(&&found[2]) {
                    found[0].to_string()
                } else {
                    format!("{}{}", &found[1], hidden_as(&found[2]))
                }
            },
        ),
        // Android calls many harmless things a token (windows, binders).
        rule(&format!(r"(?i)(token{IS}){VALUE}"), |found| {
            if random(found[2].trim_matches(['\\', '"', '\'']), 16) {
                format!("{}{}", &found[1], hidden_as(&found[2]))
            } else {
                found[0].to_string()
            }
        }),
    ];
    rules.extend(folders(home));
    rules
}

/// The user's folder is named after the user.
fn folders(home: Option<&Path>) -> Vec<Rule> {
    let mut rules = Vec::new();
    if let Some(pattern) = home.and_then(own_folder) {
        rules.push(rule(&pattern, |_| HOME.to_string()));
    }
    let in_its_place = |found: &Captures| {
        let end = found.name("end").map_or("", |end| end.as_str());
        let before = found.name("before").map_or("", |before| before.as_str());
        format!("{before}{HOME}{end}")
    };
    // Of another user of the computer, or written another way (`ADMIN~1`, a folder of MSYS, WSL or macOS).
    rules.push(rule(
        &format!(r"(?i)\b[a-z]:[\\/]+users[\\/]+{USER}"),
        in_its_place,
    ));
    rules.push(rule(
        &format!(r#"(?m)(?<before>^|[\s"'=(:/])(?:(?:/mnt)?/[a-z])?/(?:Users|home)/{USER}"#),
        in_its_place,
    ));
    rules
}

/// The pattern of `home` with any separators, or `None` for a folder too short to mean a user.
fn own_folder(home: &Path) -> Option<String> {
    let home = home.to_str()?;
    let parts: Vec<String> = home
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .map(regex::escape)
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let end = if home.ends_with(|last: char| last.is_alphanumeric()) {
        r"\b"
    } else {
        ""
    };
    let root = if home.starts_with('/') { "/" } else { "" };
    Some(format!("(?i){root}{}{end}", parts.join(r"[\\/]+")))
}

/// Whether `text` looks like a key and not like a word: at least `shortest` characters with digits among them.
fn random(text: &str, shortest: usize) -> bool {
    let of_a_key = |c: char| c.is_ascii_alphanumeric() || "._~+/=-:".contains(c);
    let digits = text.chars().filter(char::is_ascii_digit).count();
    text.len() >= shortest && digits >= 2 && text.chars().all(of_a_key)
}

/// The mask with the quotes `value` has, so that a line of JSON stays one.
fn hidden_as(value: &str) -> String {
    for quote in ["\\\"", "\"", "'"] {
        if value.starts_with(quote) {
            return format!("{quote}{HIDDEN}{quote}");
        }
    }
    HIDDEN.to_string()
}
