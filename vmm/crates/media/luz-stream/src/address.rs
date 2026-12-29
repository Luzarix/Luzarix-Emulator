// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The server a WHIP address names. The service decides by the same words where a stream may go (ADR 0044), so there is
//! one reading of an address and not two.

use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

/// How long one address of a name may take to accept a connection before the next one is tried.
const ANSWERS_WITHIN: Duration = Duration::from_secs(1);
/// Addresses of one name that are tried.
const MOST_TRIED: usize = 8;

/// Host and port of an `http://` or `https://` address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// Name or IP address, in lower case, without the brackets of IPv6.
    pub host: String,
    pub port: u16,
}

impl Server {
    pub fn of(url: &str) -> Result<Server, String> {
        let (https, rest) = match url.split_once("://") {
            Some(("https", rest)) => (true, rest),
            Some(("http", rest)) => (false, rest),
            _ => return Err(format!("not an http(s) URL: {url}")),
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let authority = authority.rsplit('@').next().unwrap_or_default();
        let default = if https { 443 } else { 80 };
        let (host, port) = match authority.strip_prefix('[') {
            Some(v6) => {
                let (host, port) = v6.split_once(']').ok_or("bad IPv6 address")?;
                let port = port.strip_prefix(':').and_then(|p| p.parse().ok());
                (host, port.unwrap_or(default))
            }
            None => match authority.rsplit_once(':') {
                Some((host, port)) => (host, port.parse().map_err(|_| "bad port")?),
                None => (authority, default),
            },
        };
        Ok(Server {
            host: host.to_ascii_lowercase(),
            port,
        })
    }

    /// The IP address, when the host is one and not a name. Only the usual way of writing it counts: what else a system
    /// takes for an address (`127.1`, `0x7f000001`) is a name here.
    pub fn address(&self) -> Option<IpAddr> {
        let address = self.host.parse::<IpAddr>().ok()?;
        Some(address.to_canonical())
    }

    /// Where the host is now: of the addresses its name has, the first one the server answers on.
    pub fn resolve(&self) -> Result<SocketAddr, String> {
        let found = (self.host.as_str(), self.port)
            .to_socket_addrs()
            .map_err(|e| format!("{}: {e}", self.host))?;
        let answers =
            |address: &SocketAddr| TcpStream::connect_timeout(address, ANSWERS_WITHIN).is_ok();
        pick(found.collect(), answers).ok_or_else(|| format!("{} has no address", self.host))
    }
}

/// A name of a computer in the local network often has its IPv6 link-local address first. Such an address means nothing
/// without its interface, which the one address a stream is held to does not carry; so it is left out when there are
/// others. The server may listen on one of the rest only: the first that accepts a connection, else the first.
fn pick(mut found: Vec<SocketAddr>, answers: impl Fn(&SocketAddr) -> bool) -> Option<SocketAddr> {
    let link_local =
        |address: &SocketAddr| matches!(address.ip(), IpAddr::V6(v6) if v6.is_unicast_link_local());
    if !found.iter().all(link_local) {
        found.retain(|address| !link_local(address));
    }
    let first = *found.first()?;
    if found.len() == 1 {
        return Some(first);
    }
    let answering = found.into_iter().take(MOST_TRIED).find(answers);
    Some(answering.unwrap_or(first))
}

/// `url` without what comes after its host and port, and without a user name in it.
pub fn origin(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return String::new();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or_default();
    format!("{scheme}://{authority}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(url: &str) -> (String, u16) {
        let server = Server::of(url).unwrap();
        (server.host, server.port)
    }

    #[test]
    fn an_address_gives_its_server() {
        assert_eq!(
            server("http://127.0.0.1:8889/dev/whip"),
            ("127.0.0.1".into(), 8889)
        );
        assert_eq!(server("https://[::1]/whip"), ("::1".into(), 443));
        assert_eq!(
            server("https://Media.Example?x"),
            ("media.example".into(), 443)
        );
        assert_eq!(
            server("http://media.example@192.0.2.1/whip"),
            ("192.0.2.1".into(), 80)
        );
        assert_eq!(
            server("http://192.0.2.1#@media.example/"),
            ("192.0.2.1".into(), 80)
        );
        for wrong in [
            "rtsp://host/x",
            "host/x",
            "http://host:port/x",
            "http://[::1/x",
        ] {
            assert!(Server::of(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn only_a_plain_address_is_one() {
        let address = |url: &str| Server::of(url).unwrap().address();
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(address("http://127.0.0.1/"), Some(loopback));
        assert_eq!(address("http://[::ffff:127.0.0.1]/"), Some(loopback));
        for name in [
            "http://127.1/",
            "http://0x7f000001/",
            "http://2130706433/",
            "http://0177.0.0.1/",
            "http://localhost/",
        ] {
            assert_eq!(address(name), None, "{name}");
        }
    }

    #[test]
    fn a_name_gives_the_address_the_server_answers_on() {
        let at = |text: &str| text.parse::<SocketAddr>().unwrap();
        let [local, away, there] = ["[fe80::1]:80", "192.0.2.1:80", "192.0.2.2:80"].map(at);
        let all = vec![local, away, there];
        assert_eq!(pick(all.clone(), |a| *a == there), Some(there));
        // Nobody answers: the first that can be used at all, so that the error names it.
        assert_eq!(pick(all.clone(), |_| false), Some(away));
        // A link-local address is not tried while there are others, whoever answers on it.
        assert_eq!(pick(all, |a| *a == local), Some(away));
        assert_eq!(pick(vec![local], |_| false), Some(local));
        assert_eq!(pick(Vec::new(), |_| true), None);
    }

    #[test]
    fn an_origin_has_no_path_and_no_user() {
        assert_eq!(
            origin("https://live.example:8443/secret/webRTC/publish?key=1"),
            "https://live.example:8443"
        );
        assert_eq!(origin("http://me:pw@host/x"), "http://host");
        assert_eq!(origin("nonsense"), "");
    }
}
