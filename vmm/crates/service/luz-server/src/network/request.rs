// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The HTTP request that opens a WebSocket: what it may ask for, from which page, and the token it carries (ADR 0031,
//! "What is checked"). Nothing of the request is repeated in an answer.

use std::net::IpAddr;

use luz_api::transport::{NETWORK_PATH, SUBPROTOCOL, TOKEN_SUBPROTOCOL};
use tungstenite::handshake::machine::TryParse;
use tungstenite::handshake::server::{Request, Response, create_response};
use tungstenite::http::HeaderValue;

pub(super) const UNAUTHORIZED: Refusal = Refusal(401, "Unauthorized", "a valid token is needed");
pub(super) const TOO_LARGE: Refusal = Refusal(
    431,
    "Request Header Fields Too Large",
    "the request is too large",
);

/// Status, its name, and why, for people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Refusal(pub(super) u16, &'static str, &'static str);

impl Refusal {
    fn bad(why: &'static str) -> Refusal {
        Refusal(400, "Bad Request", why)
    }

    fn forbidden(why: &'static str) -> Refusal {
        Refusal(403, "Forbidden", why)
    }

    pub(super) fn answer(&self) -> String {
        let Refusal(status, name, why) = self;
        let ask = if *status == 401 {
            "WWW-Authenticate: Bearer\r\n"
        } else {
            ""
        };
        format!(
            "HTTP/1.1 {status} {name}\r\n{ask}Content-Type: text/plain; charset=utf-8\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{why}\n",
            why.len() + 1
        )
    }
}

/// Who may ask.
pub(super) struct Rules {
    /// Listening on a loopback address: only loopback names reach it.
    pub(super) loopback: bool,
    pub(super) origins: Vec<String>,
    pub(super) hosts: Vec<String>,
}

/// A request in order but for its token.
pub(super) struct Asked {
    pub(super) response: Response,
    /// As it came; not checked yet, never to be shown.
    pub(super) token: Option<String>,
}

/// `head` is the whole request with its empty line.
pub(super) fn check(head: &[u8], rules: &Rules) -> Result<Asked, Refusal> {
    let request = match Request::try_parse(head) {
        Ok(Some((_, request))) => request,
        _ => return Err(Refusal::bad("not a WebSocket request")),
    };
    let address = request.uri();
    if address.query().is_some() {
        return Err(Refusal::bad(
            "the address takes no query: a token goes into a header, never into the address",
        ));
    }
    if address.host().is_some() || address.path() != NETWORK_PATH {
        return Err(Refusal(404, "Not Found", "the API is at /lea/1"));
    }
    let host = one(&request, "host")?.and_then(host_name);
    if !host.is_some_and(|name| host_allowed(&name, rules)) {
        return Err(Refusal::forbidden(
            "this host name is not allowed (`network.hosts`)",
        ));
    }
    if let Some(origin) = one(&request, "origin")? {
        let origin = origin.to_ascii_lowercase();
        if !rules.origins.contains(&origin) {
            return Err(Refusal::forbidden(
                "this web page is not allowed (`network.origins`)",
            ));
        }
    }
    let mut response =
        create_response(&request).map_err(|_| Refusal::bad("not a WebSocket request"))?;
    let token = token(&request, &mut response)?;
    Ok(Asked { response, token })
}

/// The one value of a header; twice the same header is an attempt to be read in two ways.
fn one<'a>(request: &'a Request, name: &str) -> Result<Option<&'a str>, Refusal> {
    let mut values = request.headers().get_all(name).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    match (value.to_str(), values.next()) {
        (Ok(text), None) => Ok(Some(text)),
        _ => Err(Refusal::bad("a header is not in order")),
    }
}

/// `name[:port]` or `[v6][:port]` → the name or the address, in lower case.
fn host_name(value: &str) -> Option<String> {
    let (name, port) = match value.strip_prefix('[') {
        Some(rest) => {
            let (address, port) = rest.split_once(']')?;
            (address, port)
        }
        None => value.find(':').map_or((value, ""), |at| value.split_at(at)),
    };
    let port_ok = port.is_empty()
        || port
            .strip_prefix(':')
            .is_some_and(|digits| digits.parse::<u16>().is_ok());
    (port_ok && !name.is_empty()).then(|| name.to_ascii_lowercase())
}

/// A page can make a name of its own point here, but not an address (DNS rebinding).
fn host_allowed(name: &str, rules: &Rules) -> bool {
    match name.parse::<IpAddr>() {
        Ok(address) => !rules.loopback || address.to_canonical().is_loopback(),
        Err(_) => name == "localhost" || rules.hosts.iter().any(|host| host == name),
    }
}

/// The token from `Authorization` or from a subprotocol, and the subprotocol of the answer.
fn token(request: &Request, response: &mut Response) -> Result<Option<String>, Refusal> {
    let mut tokens = Vec::new();
    if let Some(value) = one(request, "authorization")?
        && let Some((scheme, token)) = value.split_once(' ')
        && scheme.eq_ignore_ascii_case("bearer")
    {
        tokens.push(token.trim().to_string());
    }
    let mut offered = Vec::new();
    for value in request.headers().get_all("sec-websocket-protocol") {
        let value = value
            .to_str()
            .map_err(|_| Refusal::bad("a header is not in order"))?;
        offered.extend(value.split(',').map(str::trim));
    }
    tokens.extend(
        offered
            .iter()
            .filter_map(|name| name.strip_prefix(TOKEN_SUBPROTOCOL))
            .map(str::to_string),
    );
    if tokens.len() > 1 {
        return Err(Refusal::bad("one token, in one place"));
    }
    if !offered.is_empty() {
        // The answer names a subprotocol that was offered, and that must never be the one with the token.
        if !offered.contains(&SUBPROTOCOL) {
            return Err(Refusal::bad("offer the subprotocol lea.1"));
        }
        response.headers_mut().insert(
            "sec-websocket-protocol",
            HeaderValue::from_static(SUBPROTOCOL),
        );
    }
    Ok(tokens.pop())
}

#[cfg(test)]
mod tests;
