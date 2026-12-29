// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A send-only WebRTC session set up through WHIP (RFC 9725): the offer is POSTed as `application/sdp`, the answer
//! comes back with the resource's `Location`, which is DELETEd at the end.
//!
//! A session can be held to one address (`only`): neither the endpoint's name, nor a redirect, nor the resource, nor a
//! candidate in the answer makes this computer talk to another one.

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use luz_platform::media::Codec;
use str0m::change::SdpAnswer;
use str0m::media::{Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use ureq::Agent;

use crate::address::Server;
use crate::codecs::{self, names};
use crate::reach::{allowed, http_agent, local_ip};
use crate::tracks::{self, Clock};

const DATAGRAM: usize = 2000;

pub struct Session {
    pub(crate) rtc: Rtc,
    pub(crate) socket: UdpSocket,
    pub(crate) mid: Mid,
    /// The payload type of the codec that is sent.
    pub(crate) pt: Option<Pt>,
    /// The sound track of the offer.
    pub(crate) sound: Option<Mid>,
    pub(crate) clock: Clock,
    agent: Agent,
    resource: Option<String>,
    token: Option<String>,
    only: Option<IpAddr>,
    pub connected: bool,
    /// The receiver asked for a key frame (or the session just connected).
    pub key_wanted: bool,
}

/// What is offered, and where.
#[derive(Clone, Copy)]
pub struct Offer<'a> {
    pub url: &'a str,
    pub token: Option<&'a str>,
    /// The only address the session talks to.
    pub only: Option<IpAddr>,
    /// The codecs of the picture, the one we like best first.
    pub codecs: &'a [Codec],
    /// An Opus track too.
    pub sound: bool,
}

/// Why there is no session.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The server answered, and takes none of the codecs.
    Codecs(String),
    /// Anything before that: it may be about any part of the offer.
    Offer(String),
}

impl From<String> for Refused {
    fn from(error: String) -> Refused {
        Refused::Offer(error)
    }
}

/// Sends the offer; returns the address of the session's resource and the answer.
fn post(agent: &Agent, to: &Offer, offer: String) -> Result<(Option<String>, String), String> {
    let mut request = agent.post(to.url).header("Content-Type", "application/sdp");
    if let Some(token) = to.token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let mut response = request
        .send(offer)
        .map_err(|e| format!("WHIP offer: {e}"))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("WHIP answer: {e}"))?;
    if status != 201 && status != 200 {
        return Err(format!(
            "WHIP server answered {status} to an offer of {}: {}",
            names(to.codecs),
            first_line(&body)
        ));
    }
    let resource = response
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .map(|location| absolute(to.url, location));
    Ok((resource, body))
}

/// What the session wants next: to be called again at `Instant`, or it failed.
pub type Next = Result<Instant, String>;

impl Session {
    /// Offers a send-only picture; the socket's host candidate is on the interface that routes to the server.
    pub fn connect(offer: &Offer) -> Result<Session, Refused> {
        let server = Server::of(offer.url)?;
        let server = match offer.only {
            Some(address) => SocketAddr::new(address, server.port),
            None => server.resolve()?,
        };
        let socket =
            UdpSocket::bind((local_ip(server)?, 0)).map_err(|e| format!("UDP socket: {e}"))?;
        let mut config = codecs::enable(Rtc::builder().clear_codecs(), offer.codecs);
        if offer.sound {
            tracks::add_opus(config.codec_config());
        }
        let mut rtc = config.build(Instant::now());
        let local = socket.local_addr().map_err(|e| e.to_string())?;
        rtc.add_local_candidate(Candidate::host(local, "udp").map_err(|e| e.to_string())?);
        let mut change = rtc.sdp_api();
        let (mid, sound) = tracks::add(&mut change, offer.sound);
        let (sdp, pending) = change.apply().ok_or("no offer".to_string())?;
        let agent = http_agent(offer.only);
        let (resource, body) = post(&agent, offer, sdp.to_sdp_string())?;
        let accepted = SdpAnswer::from_sdp_string(&body)
            .map_err(|e| e.to_string())
            .and_then(|answer| {
                let accepted = rtc.sdp_api().accept_answer(pending, answer);
                accepted.map_err(|e| e.to_string())
            });
        let session = Session {
            rtc,
            socket,
            mid,
            pt: None,
            sound,
            clock: Clock::start(),
            agent,
            resource,
            token: offer.token.map(str::to_string),
            only: offer.only,
            connected: false,
            key_wanted: true,
        };
        let refused = match accepted {
            Err(error) => Refused::Offer(format!("WHIP answer: {error}")),
            Ok(_) if session.codecs().is_empty() => {
                let ours = names(offer.codecs);
                Refused::Codecs(format!("the WHIP server refused the picture as {ours}"))
            }
            Ok(_) => return Ok(session),
        };
        session.close(); // the server keeps nothing of a session that never was
        Err(refused)
    }

    /// Sends what the session has to send; returns when it next wants to be called.
    pub fn drive(&mut self) -> Next {
        loop {
            match self.rtc.poll_output().map_err(|e| e.to_string())? {
                Output::Transmit(t) if !allowed(self.only, t.destination) => {}
                Output::Transmit(t) => {
                    // A lost datagram is WebRTC's business; a dead route shows as a disconnect.
                    let _ = self.socket.send_to(&t.contents, t.destination);
                }
                Output::Timeout(at) => return Ok(at),
                Output::Event(Event::Connected) => {
                    self.connected = true;
                    self.key_wanted = true;
                }
                Output::Event(Event::IceConnectionStateChange(
                    IceConnectionState::Disconnected,
                )) => {
                    return Err("the WebRTC session was disconnected".into());
                }
                Output::Event(Event::KeyframeRequest(_)) => self.key_wanted = true,
                Output::Event(_) => {}
            }
        }
    }

    /// Waits for a datagram until `until` and gives it (or the time) to the session.
    pub fn receive(&mut self, until: Instant) -> Result<(), String> {
        let wait = until
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        self.socket
            .set_read_timeout(Some(wait))
            .map_err(|e| e.to_string())?;
        let mut buffer = [0u8; DATAGRAM];
        let input = match self.socket.recv_from(&mut buffer) {
            Ok((n, source)) if allowed(self.only, source) => {
                let destination = self.socket.local_addr().map_err(|e| e.to_string())?;
                let Ok(contents) = buffer[..n].try_into() else {
                    return self.pass_time(); // a wake-up call, or a stray datagram
                };
                Input::Receive(
                    Instant::now(),
                    Receive {
                        proto: Protocol::Udp,
                        source,
                        destination,
                        contents,
                    },
                )
            }
            _ => Input::Timeout(Instant::now()),
        };
        self.rtc.handle_input(input).map_err(|e| e.to_string())
    }

    /// Tells the session what time it is; what was written leaves then.
    pub(crate) fn pass_time(&mut self) -> Result<(), String> {
        let now = Input::Timeout(Instant::now());
        self.rtc.handle_input(now).map_err(|e| e.to_string())
    }

    /// Ends the session at the server (DELETE of the WHIP resource).
    pub fn close(self) {
        if let Some(resource) = &self.resource {
            let mut request = self.agent.delete(resource);
            if let Some(token) = &self.token {
                request = request.header("Authorization", format!("Bearer {token}"));
            }
            let _ = request.call();
        }
    }
}

/// `location` against the endpoint `url` (servers answer with a path).
fn absolute(url: &str, location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_string();
    }
    let scheme_end = url.find("://").map_or(0, |i| i + 3);
    let origin_end = url[scheme_end..]
        .find('/')
        .map_or(url.len(), |i| scheme_end + i);
    format!("{}{}", &url[..origin_end], location)
}

fn first_line(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resource_is_against_its_endpoint() {
        assert_eq!(
            absolute("http://h:1/a/whip", "/a/whip/res"),
            "http://h:1/a/whip/res"
        );
        assert_eq!(absolute("http://h:1/a/whip", "https://o/x"), "https://o/x");
    }
}
