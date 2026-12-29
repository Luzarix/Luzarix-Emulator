// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Limits before anybody is known (ADR 0031): places for connections, and answers to wrong tokens that come later and
//! later.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::outbox::Link;

const CONNECTIONS: usize = 64;
/// Not signed in yet, in all and from one address.
const WAITING: usize = 16;
const WAITING_FROM_ONE: usize = 8;

const FIRST_DELAY: Duration = Duration::from_millis(250);
const LONGEST_DELAY: Duration = Duration::from_secs(8);
const FORGOTTEN_AFTER: Duration = Duration::from_secs(600);
const ADDRESSES_KEPT: usize = 1024;

/// One IPv4 address, or the /64 a single IPv6 host can choose addresses from.
fn source(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) => {
            let [a, b, c, d, ..] = v6.segments();
            IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0))
        }
        v4 => v4,
    }
}

#[derive(Default)]
struct Places {
    taken: usize,
    /// Of `taken`: not signed in yet, by address.
    waiting: HashMap<IpAddr, usize>,
    /// The sockets of those who have a place.
    links: Vec<Arc<Link>>,
    /// The network was switched off or moved: nobody gets a place any more.
    closed: bool,
}

/// The places for connections.
#[derive(Default)]
pub(super) struct Gate {
    places: Mutex<Places>,
}

impl Gate {
    /// A place for a connection from `address`, or `None` when there is none for it.
    pub(super) fn admit(self: &Arc<Self>, address: IpAddr) -> Option<Place> {
        let source = source(address);
        let mut places = self.lock();
        let waiting: usize = places.waiting.values().sum();
        let from_one = places.waiting.get(&source).copied().unwrap_or(0);
        if places.closed
            || places.taken >= CONNECTIONS
            || waiting >= WAITING
            || from_one >= WAITING_FROM_ONE
        {
            return None;
        }
        places.taken += 1;
        *places.waiting.entry(source).or_default() += 1;
        Some(Place {
            gate: self.clone(),
            waiting: Some(source),
            link: None,
        })
    }

    /// Ends every connection and admits no other.
    pub(super) fn close(&self) {
        let links = {
            let mut places = self.lock();
            places.closed = true;
            std::mem::take(&mut places.links)
        };
        for link in links {
            link.end();
        }
    }

    pub(super) fn closed(&self) -> bool {
        self.lock().closed
    }

    fn lock(&self) -> MutexGuard<'_, Places> {
        self.places.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The place of one connection, free again when dropped.
pub(super) struct Place {
    gate: Arc<Gate>,
    waiting: Option<IpAddr>,
    link: Option<Arc<Link>>,
}

impl Place {
    /// The connection of this place, which [`Gate::close`] ends; `false`: the gate is closed already.
    pub(super) fn hold(&mut self, link: &Arc<Link>) -> bool {
        let mut places = self.gate.lock();
        if places.closed {
            return false;
        }
        places.links.push(link.clone());
        self.link = Some(link.clone());
        true
    }

    /// The client signed in: it no longer holds a place of those who have not.
    pub(super) fn signed_in(&mut self) {
        let Some(source) = self.waiting.take() else {
            return;
        };
        let mut places = self.gate.lock();
        if let Some(count) = places.waiting.get_mut(&source) {
            *count -= 1;
            if *count == 0 {
                places.waiting.remove(&source);
            }
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.signed_in();
        let mut places = self.gate.lock();
        places.taken -= 1;
        if let Some(link) = &self.link {
            places.links.retain(|held| !Arc::ptr_eq(held, link));
        }
    }
}

/// Wrong tokens by address: how many, and when the last one came.
#[derive(Default)]
pub(super) struct Delays {
    wrong: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

impl Delays {
    /// Counts a wrong token from `address`: how many there were lately, and how long its answer waits. Only the answer
    /// waits. A right token is never held back, or any program on this computer could lock the user out.
    pub(super) fn wrong(&self, address: IpAddr, now: Instant) -> (u32, Duration) {
        let mut wrong = self.wrong.lock().unwrap_or_else(PoisonError::into_inner);
        wrong.retain(|_, (_, at)| now.saturating_duration_since(*at) < FORGOTTEN_AFTER);
        let source = source(address);
        if wrong.len() >= ADDRESSES_KEPT && !wrong.contains_key(&source) {
            let oldest = wrong.iter().min_by_key(|(_, (_, at))| *at);
            if let Some(oldest) = oldest.map(|(address, _)| *address) {
                wrong.remove(&oldest);
            }
        }
        let (count, at) = wrong.entry(source).or_insert((0, now));
        *count = count.saturating_add(1);
        *at = now;
        let doubled = FIRST_DELAY.saturating_mul(1 << (*count - 1).min(16));
        (*count, doubled.min(LONGEST_DELAY))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(last: u8) -> IpAddr {
        IpAddr::from([192, 0, 2, last])
    }

    #[test]
    fn places_are_bounded_and_come_back() {
        let gate = Arc::new(Gate::default());
        let mut one: Vec<Place> = (0..8).filter_map(|_| gate.admit(v4(1))).collect();
        assert_eq!(one.len(), 8);
        assert!(gate.admit(v4(1)).is_none(), "one address");
        let two: Vec<Place> = (0..8).filter_map(|_| gate.admit(v4(2))).collect();
        assert_eq!(two.len(), 8);
        assert!(gate.admit(v4(3)).is_none(), "all addresses");
        one[0].signed_in();
        one[0].signed_in();
        let back = gate.admit(v4(1));
        assert!(back.is_some() && gate.admit(v4(1)).is_none());
        drop((one, two, back));
        assert_eq!(gate.lock().taken, 0);
        assert!(gate.lock().waiting.is_empty());

        let mut all = Vec::new();
        while let Some(mut place) = gate.admit(v4(1)) {
            place.signed_in();
            all.push(place);
        }
        assert_eq!(all.len(), CONNECTIONS);
    }

    #[test]
    fn an_ipv6_host_is_its_network() {
        let gate = Arc::new(Gate::default());
        let host = |last: u16| IpAddr::from([0x2001, 0xdb8, 0, 1, 0, 0, 0, last]);
        let held: Vec<Place> = (0..9).filter_map(|n| gate.admit(host(n))).collect();
        assert_eq!(held.len(), 8);
        assert_eq!(source("::ffff:192.0.2.1".parse().unwrap()), v4(1));
    }

    #[test]
    fn wrong_tokens_wait_longer_and_are_forgotten() {
        let delays = Delays::default();
        let start = Instant::now();
        let waits: Vec<u128> = (0..8)
            .map(|_| delays.wrong(v4(1), start).1.as_millis())
            .collect();
        assert_eq!(waits, [250, 500, 1000, 2000, 4000, 8000, 8000, 8000]);
        assert_eq!(delays.wrong(v4(2), start), (1, FIRST_DELAY));
        assert_eq!(
            delays.wrong(v4(1), start + FORGOTTEN_AFTER),
            (1, FIRST_DELAY)
        );
        for n in 0..3000u32 {
            delays.wrong(IpAddr::from(n.to_be_bytes()), start + FORGOTTEN_AFTER);
        }
        assert!(delays.wrong.lock().unwrap().len() <= ADDRESSES_KEPT);
    }
}
