// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `proxies …` of the command line (ADR 0049). A password comes in an address, a file or stdin, and never out again.

use serde_json::{Value, json};

use crate::args::{Command, Words};

const ADD: &str = "proxies add <url>|- [--name NAME] [--rotate-url LINK]";
const IMPORT: &str = "proxies import <file>|- [--kind http|socks4|socks5]";
const UPDATE: &str = "proxies update <proxy> [--url URL|-] [--name NAME] [--rotate-url LINK]";
const CHECK: &str = "proxies check <proxy>|<url>|--all [--service URL]";
const ROTATE: &str = "proxies rotate <proxy> [--service URL]";

/// Instead of an address or a file: it is read from stdin, where no other program sees it.
pub const STDIN: &str = "-";

/// What to do with the list of proxies. A proxy is named by its id, its name or its `host:port`.
#[derive(Debug, Clone, PartialEq)]
pub enum ProxyCommand {
    List,
    /// The params of `proxies.add`; `url` may be [`STDIN`].
    Add(Value),
    Import {
        file: String,
        kind: Option<String>,
    },
    /// The params of `proxies.update` without the proxy; `url` may be [`STDIN`].
    Update {
        proxy: String,
        changes: Value,
    },
    Delete {
        proxy: String,
        detach: bool,
    },
    /// A proxy of the list, or the address of another one; `service` tells the exit address.
    Check {
        proxy: String,
        service: Option<String>,
    },
    CheckAll {
        service: Option<String>,
    },
    Rotate {
        proxy: String,
        service: Option<String>,
    },
}

pub fn proxies(rest: &[String]) -> Result<Command, String> {
    let (verb, rest) = match rest.split_first() {
        Some((verb, rest)) => (verb.as_str(), rest),
        None => ("list", rest),
    };
    let mut words = Words::split(rest)?;
    let command = match verb {
        "list" => {
            words.finish(0, "proxies [list]")?;
            ProxyCommand::List
        }
        "add" => {
            let mut params = named(&mut words);
            params["url"] = json!(words.finish(1, ADD)?.remove(0));
            ProxyCommand::Add(params)
        }
        "import" => {
            let kind = words.value("--kind");
            if let Some(kind) = &kind
                && !["http", "socks4", "socks5"].contains(&kind.as_str())
            {
                return Err(format!("no kind `{kind}` (usage: luzctl {IMPORT})"));
            }
            let file = words.finish(1, IMPORT)?.remove(0);
            ProxyCommand::Import { file, kind }
        }
        "update" => update(words)?,
        "delete" | "rm" => {
            let detach = words.flag("--detach");
            let proxy = words
                .finish(1, "proxies delete <proxy> [--detach]")?
                .remove(0);
            ProxyCommand::Delete { proxy, detach }
        }
        "check" => {
            let (all, service) = (words.flag("--all"), words.value("--service"));
            let mut proxies = words.finish(usize::from(!all), CHECK)?;
            match proxies.pop() {
                Some(proxy) => ProxyCommand::Check { proxy, service },
                None => ProxyCommand::CheckAll { service },
            }
        }
        "rotate" => ProxyCommand::Rotate {
            service: words.value("--service"),
            proxy: words.finish(1, ROTATE)?.remove(0),
        },
        other => return Err(format!("unknown proxies command `{other}`")),
    };
    Ok(Command::Proxies(command))
}

/// `--name` and `--rotate-url` as members of the params.
fn named(words: &mut Words) -> Value {
    let mut params = json!({});
    for (option, member) in [("--name", "name"), ("--rotate-url", "rotate_url")] {
        if let Some(value) = words.value(option) {
            params[member] = json!(value);
        }
    }
    params
}

fn update(mut words: Words) -> Result<ProxyCommand, String> {
    let mut changes = named(&mut words);
    if let Some(url) = words.value("--url") {
        changes["url"] = json!(url);
    }
    let proxy = words.finish(1, UPDATE)?.remove(0);
    if changes == json!({}) {
        return Err(format!("nothing to change (usage: luzctl {UPDATE})"));
    }
    Ok(ProxyCommand::Update { proxy, changes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::parse;

    fn command(line: &str) -> Result<ProxyCommand, String> {
        let words: Vec<String> = line.split(' ').map(str::to_string).collect();
        match parse(&words)?.command {
            Command::Proxies(command) => Ok(command),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn command_lines() {
        assert_eq!(command("proxies"), Ok(ProxyCommand::List));
        assert_eq!(command("proxies list"), Ok(ProxyCommand::List));
        let params = json!({ "url": "-", "name": "DE", "rotate_url": "https://p.example/r" });
        let line = "proxies add - --name DE --rotate-url https://p.example/r";
        assert_eq!(command(line), Ok(ProxyCommand::Add(params)));
        let import = ProxyCommand::Import {
            file: "list.txt".into(),
            kind: Some("socks5".into()),
        };
        assert_eq!(command("proxies import list.txt --kind socks5"), Ok(import));
        let update = ProxyCommand::Update {
            proxy: "DE".into(),
            changes: json!({ "url": "http://h:1" }),
        };
        assert_eq!(command("proxies update DE --url http://h:1"), Ok(update));
        let delete = ProxyCommand::Delete {
            proxy: "DE".into(),
            detach: true,
        };
        assert_eq!(command("proxies delete DE --detach"), Ok(delete));
        let all = ProxyCommand::CheckAll { service: None };
        assert_eq!(command("proxies check --all"), Ok(all));
        let one = ProxyCommand::Check {
            proxy: "DE".into(),
            service: Some("https://ip.example/".into()),
        };
        let line = "proxies check DE --service https://ip.example/";
        assert_eq!(command(line), Ok(one));
    }

    #[test]
    fn refusals() {
        for line in [
            "proxies add",
            "proxies import",
            "proxies import a --kind ftp",
            "proxies update DE",
            "proxies check",
            "proxies check DE --all",
            "proxies rotate",
            "proxies teleport",
        ] {
            assert!(command(line).is_err(), "{line}");
        }
    }
}
