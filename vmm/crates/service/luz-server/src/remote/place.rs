// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where a client may send a screen (ADR 0044): `stream.start` makes this computer connect to an address the client names.

use std::net::IpAddr;

use luz_api::protocol::ErrorKind;
use luz_api::types::access::Rights;
use luz_stream::Server;

use super::Remote;
use crate::service::{Failure, fail};

/// Where a client may send a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Place {
    Anywhere,
    /// This address only, whatever name the endpoint has.
    Address(IpAddr),
    /// The address this server has when the stream starts, and no other one.
    Listed(Server),
}

impl Place {
    /// The only address the stream may talk to; `None`: any. A name is looked up here, once.
    pub(crate) fn address(&self) -> Result<Option<IpAddr>, Failure> {
        match self {
            Place::Anywhere => Ok(None),
            Place::Address(address) => Ok(Some(*address)),
            Place::Listed(server) => match server.resolve() {
                Ok(address) => Ok(Some(address.ip().to_canonical())),
                Err(problem) => Err(fail(ErrorKind::Resource, problem)),
            },
        }
    }
}

impl Remote {
    /// Where `stream.start` may send to with `url`: below `manage` to the client's own address, or to one of `hosts`
    /// (`network.stream_hosts`). Hosts are compared as they were read, never as texts of an address.
    pub(crate) fn stream_place(&self, url: &str, hosts: &[String]) -> Result<Place, Failure> {
        if self.manages() {
            return Ok(Place::Anywhere);
        }
        let server = Server::of(url)
            .map_err(|error| fail(ErrorKind::InvalidParams, error).with_detail("url"))?;
        let address = server.address();
        // The usual name of a computer for itself, when the client is on this one.
        let here = server.host == "localhost" && self.address.is_loopback();
        if address == Some(self.address) || here {
            return Ok(Place::Address(self.address));
        }
        if let Some(address) = address
            && hosts.contains(&address.to_string())
        {
            return Ok(Place::Address(address));
        }
        if address.is_none() && hosts.contains(&server.host) {
            return Ok(Place::Listed(server));
        }
        let what =
            "a stream to another address than the client's own and those of `network.stream_hosts`";
        Err(self.needs(Rights::Manage, what, "stream.start"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{refusal, remote};
    use super::*;

    #[test]
    fn a_screen_goes_to_the_client_or_a_listed_host() {
        let viewer = remote(Rights::View, None);
        let hosts = ["media.example".to_string(), "2001:db8::7".to_string()];
        let place = |url: &str| viewer.stream_place(url, &hosts);
        let own = Place::Address(viewer.address);
        assert_eq!(place("http://192.0.2.5:8889/a/whip").unwrap(), own);
        assert_eq!(place("http://[::ffff:192.0.2.5]/a").unwrap(), own);
        let listed = place("https://MEDIA.example/a/whip").unwrap();
        assert!(matches!(listed, Place::Listed(server) if server.host == "media.example"));
        let v6 = Place::Address("2001:db8::7".parse().unwrap());
        assert_eq!(place("https://[2001:DB8:0::7]/a").unwrap(), v6);
        for url in [
            "http://192.0.2.6/a",
            "http://127.0.0.1:7440/a",
            "http://localhost:7440/a",
            "http://0.0.0.0/a",
            "http://[::1]/a",
            "http://192.0.2.05/a",
            "http://3221225989/a",
            "http://media.example.evil.test/a",
            "http://evil.test/media.example",
            "http://media.example@evil.test/a",
            "http://evil.test#@media.example/a",
            "http://evil.test\\@media.example.evil.test/a",
            "http://sub.media.example/a",
            "http://media.example./a",
        ] {
            assert_eq!(refusal(place(url).map(drop)).1, "stream.start", "{url}");
        }
        assert_eq!(
            place("file:///c:/a").unwrap_err().data.kind,
            ErrorKind::InvalidParams
        );
        let here = Remote {
            address: "127.0.0.1".parse().unwrap(),
            ..viewer.clone()
        };
        let own = Place::Address(here.address);
        assert_eq!(
            here.stream_place("http://localhost:8889/a", &[]).unwrap(),
            own
        );
        assert!(here.stream_place("http://[::1]:8889/a", &[]).is_err());
        let manager = remote(Rights::Manage, None);
        assert_eq!(
            manager.stream_place("http://10.0.0.1/", &[]).unwrap(),
            Place::Anywhere
        );
    }
}
