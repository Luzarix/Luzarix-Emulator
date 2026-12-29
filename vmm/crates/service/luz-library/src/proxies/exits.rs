// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! What the checks of a proxy know together (ADR 0052): the place and the system of an exit address are asked for once, and
//! how long an address lasts shows only from one check to the next.

use luz_api::types::proxies::ProxyCheck;

use super::Entry;

/// A check with what those before it knew.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub found: ProxyCheck,
    pub(super) exit_after_ms: Option<u64>,
}

impl Entry {
    /// The exit address whose place and system the last check knows.
    pub fn known_exit(&self) -> Option<&str> {
        let last = self.kept.last_check.as_ref()?;
        let complete = last.city.is_some() && last.system.is_some();
        last.exit_ip.as_deref().filter(|_| complete)
    }

    /// `now` with what the checks before it knew: the place of an address that stayed, and the shortest life of one that
    /// came and went. One change alone tells no life: a home line gets another address once a day, and two checks can
    /// fall around that moment. `by_itself`: nobody asked the proxy for another address.
    pub fn followed(&self, mut now: ProxyCheck, by_itself: bool) -> Checked {
        let mut exit_after_ms = None;
        if let Some(before) = &self.kept.last_check {
            let mut life = None;
            match (&before.exit_ip, &now.exit_ip) {
                (Some(then), Some(here)) if then == here => {
                    exit_after_ms = self.kept.exit_after_ms;
                    keep_place(before, &mut now);
                }
                (Some(_), Some(_)) => {
                    exit_after_ms = Some(before.checked_at_ms);
                    let since = self.kept.exit_after_ms.filter(|_| by_itself);
                    let lasted = since.map(|since| now.checked_at_ms.saturating_sub(since) / 1000);
                    life = lasted.map(|seconds| u32::try_from(seconds).unwrap_or(u32::MAX));
                }
                _ => {}
            }
            let lives = [before.exit_lasts_s, now.exit_lasts_s, life];
            now.exit_lasts_s = lives.into_iter().flatten().min();
        }
        Checked {
            found: now,
            exit_after_ms,
        }
    }
}

/// The country goes with its city: two services can disagree about an address.
fn keep_place(before: &ProxyCheck, now: &mut ProxyCheck) {
    if now.city.is_none() && before.city.is_some() {
        now.country.clone_from(&before.country);
        now.city.clone_from(&before.city);
        now.time_zone.clone_from(&before.time_zone);
        now.location = before.location;
        now.network.clone_from(&before.network);
    }
    now.system = now.system.or(before.system);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proxies::ProxyAddress;
    use luz_api::types::proxies::ExitSystem;
    use luz_control::protocol::types::net::ProxyKind;
    use serde_json::json;

    const ONE: &str = "192.0.2.1";
    const TWO: &str = "192.0.2.2";
    const THREE: &str = "192.0.2.3";

    fn check(second: u64, exit: &str) -> ProxyCheck {
        let mut check =
            json!({ "ok": !exit.is_empty(), "checked_at_ms": second * 1000, "udp": false });
        if !exit.is_empty() {
            check["exit_ip"] = json!(exit);
        }
        serde_json::from_value(check).unwrap()
    }

    fn entry() -> Entry {
        let address = ProxyAddress {
            kind: ProxyKind::Http,
            host: "h".into(),
            port: 1,
            username: None,
            password: None,
        };
        Entry::create(&address, None, None).unwrap()
    }

    fn note(entry: &mut Entry, now: ProxyCheck, by_itself: bool) {
        let checked = entry.followed(now, by_itself);
        entry.kept.last_check = Some(checked.found);
        entry.kept.exit_after_ms = checked.exit_after_ms;
    }

    /// The shortest life after checks in turn: the second, the exit address (none: it failed), whether it was left alone.
    fn lasts(checks: &[(u64, &str, bool)]) -> Option<u32> {
        let mut entry = entry();
        for (second, exit, by_itself) in checks {
            note(&mut entry, check(*second, exit), *by_itself);
        }
        entry.kept.last_check.unwrap().exit_lasts_s
    }

    #[test]
    fn one_change_does_not_tell_how_long_an_address_lasts() {
        assert_eq!(lasts(&[(1, ONE, true)]), None);
        assert_eq!(lasts(&[(1, ONE, true), (300, ONE, true)]), None);
        assert_eq!(lasts(&[(1, ONE, true), (22, TWO, true)]), None);
    }

    #[test]
    fn an_address_that_came_and_went_lasted_at_most_from_neighbour_to_neighbour() {
        let mut checks = vec![(1, ONE, true), (60, TWO, true), (200, TWO, true)];
        checks.push((321, THREE, true));
        assert_eq!(lasts(&checks), Some(320));
        checks.extend([(9000, ONE, true), (9900, "", true), (9950, TWO, true)]);
        assert_eq!(lasts(&checks), Some(320), "the shortest one stays");
        let asked_for = [(1, ONE, true), (60, TWO, false), (90, THREE, false)];
        assert_eq!(lasts(&asked_for), None);
    }

    #[test]
    fn the_place_of_an_address_that_stayed_is_kept() {
        let mut entry = entry();
        assert_eq!(entry.known_exit(), None);
        let mut full = check(1, ONE);
        (full.city, full.country) = (Some("Amsterdam".into()), Some("NL".into()));
        full.time_zone = Some("Europe/Amsterdam".into());
        full.system = Some(ExitSystem::Linux);
        note(&mut entry, full.clone(), true);
        assert_eq!(entry.known_exit(), Some(ONE));
        let mut again = check(60, ONE);
        again.country = Some("DE".into());
        let found = entry.followed(again, true).found;
        assert_eq!((found.city, found.country), (full.city, full.country));
        assert_eq!(
            (found.time_zone, found.system),
            (full.time_zone, full.system)
        );
        let moved = entry.followed(check(60, TWO), true).found;
        assert_eq!((moved.city, moved.system), (None, None));
    }
}
