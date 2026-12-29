// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One proxy of the list: what clients see of it, its address with the password opened, its changes.

use std::io;

use luz_api::protocol::{ErrorKind, ErrorObject};
use luz_api::types::proxies::{ProxyInfo, ProxyName};
use luz_config::network::ProxyId;

use super::address::ProxyAddress;
use super::file::{Kept, Sealed};
use super::{Result, fail};
use crate::ids::random_device_id;

const PROBLEM: &str = "its password or rotation link was stored by another user or on another computer: enter it again";

/// One proxy of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub(super) kept: Kept,
    /// Its secrets open for this user on this computer.
    opens: bool,
}

/// What `proxies.update` changes; `None` stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub address: Option<ProxyAddress>,
    /// `Some(None)` takes it away.
    pub name: Option<Option<String>>,
    pub rotate_url: Option<Option<String>>,
}

fn seal(secret: &str) -> Result<Sealed> {
    Sealed::of(secret).map_err(|error| {
        let (kind, message) = match error.kind() {
            io::ErrorKind::Unsupported => (
                ErrorKind::NotSupported,
                "passwords and rotation links of proxies cannot be kept on this system yet",
            ),
            _ => (
                ErrorKind::Resource,
                "the system could not seal the password",
            ),
        };
        fail(kind, message).with_detail(error.to_string())
    })
}

fn sealed(secret: Option<&str>) -> Result<Option<Sealed>> {
    secret.map(seal).transpose()
}

impl Entry {
    pub(super) fn of_file(kept: Kept) -> Entry {
        let secrets = [&kept.password, &kept.rotate_url];
        let opens = secrets.into_iter().flatten().all(|s| s.open().is_some());
        Entry { kept, opens }
    }

    pub(super) fn create(
        address: &ProxyAddress,
        name: Option<String>,
        rotate_url: Option<&str>,
    ) -> Result<Entry> {
        let id = random_device_id().map_err(|e| fail(ErrorKind::Resource, e.to_string()))?;
        let kept = Kept {
            id,
            name,
            kind: address.kind,
            host: address.host.clone(),
            port: address.port,
            username: address.username.clone(),
            password: sealed(address.password.as_deref())?,
            rotate_url: sealed(rotate_url)?,
            last_check: None,
            exit_after_ms: None,
        };
        Ok(Entry { kept, opens: true })
    }

    pub fn id(&self) -> &str {
        &self.kept.id
    }

    /// The name, or `host:port` when it has none.
    pub fn label(&self) -> String {
        let named = self.kept.name.clone();
        named.unwrap_or_else(|| format!("{}:{}", self.kept.host, self.kept.port))
    }

    /// The proxy as clients see it, with the `devices` that name it.
    pub fn info(&self, devices: Vec<String>) -> ProxyInfo {
        let kept = &self.kept;
        ProxyInfo {
            id: ProxyId(kept.id.clone()),
            name: kept.name.clone().map(ProxyName),
            kind: kept.kind,
            host: kept.host.clone(),
            port: kept.port,
            username: kept.username.clone(),
            has_password: kept.password.is_some(),
            can_rotate: kept.rotate_url.is_some(),
            devices,
            last_check: kept.last_check.clone(),
            problem: (!self.opens).then(|| PROBLEM.into()),
        }
    }

    /// The address with its password; `resource` when that does not open here.
    pub fn address(&self) -> Result<ProxyAddress> {
        Ok(ProxyAddress {
            password: open(self.kept.password.as_ref())?,
            ..self.open_address()
        })
    }

    /// The address as far as everybody sees it.
    pub fn open_address(&self) -> ProxyAddress {
        ProxyAddress {
            kind: self.kept.kind,
            host: self.kept.host.clone(),
            port: self.kept.port,
            username: self.kept.username.clone(),
            password: None,
        }
    }

    /// The link that changes its exit address.
    pub fn rotate_url(&self) -> Result<Option<String>> {
        open(self.kept.rotate_url.as_ref())
    }

    /// Whether it is the same server with the same user, whatever the password.
    fn has_address(&self, address: &ProxyAddress) -> bool {
        let kept = &self.kept;
        kept.host == address.host
            && kept.port == address.port
            && kept.kind == address.kind
            && kept.username == address.username
    }

    fn has_password(&self, address: &ProxyAddress) -> bool {
        self.address()
            .is_ok_and(|kept| kept.password == address.password)
    }

    /// Whether `other` is this proxy with the same address and password.
    pub(super) fn same_target(&self, other: &Entry) -> bool {
        // A password that did not change keeps its sealed form.
        self.kept.id == other.kept.id
            && self.kept.password == other.kept.password
            && self.has_address(&other.open_address())
    }

    /// This proxy with `change`; whether devices reach it differently from now on. Without a password in the new address
    /// the kept one stays with the same host and user: no other host is ever told it. The last check goes with the address
    /// it was made for.
    pub fn changed(&self, change: Change) -> Result<(Entry, bool)> {
        let mut entry = self.clone();
        let mut moved = false;
        if let Some(address) = change.address {
            let same_login =
                self.kept.host == address.host && self.kept.username == address.username;
            let keeps = address.password.is_none() && same_login;
            moved = !self.has_address(&address) || !(keeps || self.has_password(&address));
            if moved {
                let kept = &mut entry.kept;
                (kept.kind, kept.port) = (address.kind, address.port);
                kept.host.clone_from(&address.host);
                kept.username.clone_from(&address.username);
                (kept.last_check, kept.exit_after_ms) = (None, None);
                if !keeps {
                    kept.password = sealed(address.password.as_deref())?;
                }
            }
        }
        if let Some(name) = change.name {
            entry.kept.name = name;
        }
        if let Some(link) = change.rotate_url {
            entry.kept.rotate_url = sealed(link.as_deref())?;
        }
        Ok((Entry::of_file(entry.kept), moved))
    }
}

fn open(secret: Option<&Sealed>) -> Result<Option<String>> {
    let Some(sealed) = secret else {
        return Ok(None);
    };
    let opened: std::result::Result<String, ErrorObject> = sealed.open().ok_or_else(|| {
        fail(
            ErrorKind::Resource,
            format!("the proxy cannot be used: {PROBLEM}"),
        )
    });
    opened.map(Some)
}
