// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What a stream's session reaches: HTTP for WHIP, and which addresses it may talk to (ADR 0044).

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::Duration;

use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Error};

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);

/// Whether the session may send to `peer` and listen to it.
pub fn allowed(only: Option<IpAddr>, peer: SocketAddr) -> bool {
    only.is_none_or(|only| peer.ip().to_canonical() == only.to_canonical())
}

/// Every name is this address.
#[derive(Debug)]
struct Only(IpAddr);

impl Resolver for Only {
    fn resolve(
        &self,
        uri: &Uri,
        _config: &Config,
        _timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let https = uri.scheme_str() == Some("https");
        let port = uri.port_u16().unwrap_or(if https { 443 } else { 80 });
        let mut found = self.empty();
        found.push(SocketAddr::new(self.0, port));
        Ok(found)
    }
}

/// HTTP for WHIP: the system's TLS (SChannel) and root certificates, status codes as answers. With `only` nothing but this
/// address is reached: a redirect is an answer like another, and no proxy of the environment resolves names itself.
pub fn http_agent(only: Option<IpAddr>) -> Agent {
    let config = Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .http_status_as_error(false)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        );
    match only {
        Some(address) => Agent::with_parts(
            config.max_redirects(0).proxy(None).build(),
            DefaultConnector::default(),
            Only(address),
        ),
        None => Agent::new_with_config(config.build()),
    }
}

/// The local address that routes to the WHIP server (no datagram is sent: `connect` on UDP only picks the route).
pub fn local_ip(server: SocketAddr) -> Result<IpAddr, String> {
    let probe = UdpSocket::bind(if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })
    .map_err(|e| e.to_string())?;
    probe
        .connect(server)
        .map_err(|e| format!("no route to {server}: {e}"))?;
    Ok(probe.local_addr().map_err(|e| e.to_string())?.ip())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use luz_platform::media::Codec;

    use super::*;
    use crate::whip::{Offer, Refused, Session};

    #[test]
    fn one_address_and_no_other() {
        let peer = |text: &str| text.parse::<SocketAddr>().unwrap();
        let only = Some("192.0.2.7".parse().unwrap());
        assert!(allowed(None, peer("198.51.100.1:9")));
        assert!(allowed(only, peer("192.0.2.7:9")));
        assert!(allowed(only, peer("[::ffff:192.0.2.7]:9")));
        assert!(!allowed(only, peer("192.0.2.8:9")) && !allowed(only, peer("127.0.0.1:9")));
    }

    /// Answers one request on loopback with `answer` and returns its first line.
    fn server(answer: &'static str) -> (u16, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let serving = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            // All of it: closing on what was not read takes the answer back.
            socket
                .set_read_timeout(Some(Duration::from_millis(300)))
                .unwrap();
            let mut request = Vec::new();
            let _ = socket.read_to_end(&mut request);
            socket.write_all(answer.as_bytes()).unwrap();
            let text = String::from_utf8_lossy(&request).into_owned();
            text.lines().next().unwrap_or_default().into()
        });
        (port, serving)
    }

    #[test]
    fn a_held_session_follows_nobody_elsewhere() {
        let loopback = Some("127.0.0.1".parse().unwrap());
        // A name that resolves to nothing, and to this address here.
        let (port, serving) = server("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        let answer = http_agent(loopback)
            .get(format!("http://media.invalid:{port}/a"))
            .call();
        assert_eq!(answer.unwrap().status(), 200);
        assert_eq!(serving.join().unwrap(), "GET /a HTTP/1.1");

        let (other, reached) = (
            TcpListener::bind("127.0.0.1:0").unwrap(),
            "http://127.0.0.1",
        );
        other.set_nonblocking(true).unwrap();
        let there = other.local_addr().unwrap().port();
        let answer = format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: {reached}:{there}/b\r\nContent-Length: 0\r\n\r\n"
        );
        let (port, serving) = server(Box::leak(answer.into_boxed_str()));
        let url = format!("http://media.invalid:{port}/a");
        let offer = Offer {
            url: &url,
            token: None,
            only: loopback,
            codecs: &[Codec::H264],
            sound: false,
        };
        let Some(Refused::Offer(error)) = Session::connect(&offer).err() else {
            panic!("the redirect is an error");
        };
        assert!(error.contains("307"), "{error}");
        assert_eq!(serving.join().unwrap(), "POST /a HTTP/1.1");
        assert!(other.accept().is_err(), "the redirect was not followed");
    }
}
