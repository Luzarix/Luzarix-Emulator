// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A client that signed in over the network, and what its token lets it do.

use std::net::IpAddr;

use luz_api::protocol::{Call, ErrorKind};
use luz_api::types::access::Rights;
use sha2::{Digest, Sha256};

use super::{About, DEVICE_EVENTS, DEVICE_METHODS, EVENTS, METHODS, May, Row};
use crate::service::{Failure, fail};

/// What a token allows (ADR 0044), fixed for its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Grant {
    pub(crate) rights: Rights,
    /// Ids of the only devices there are for its clients; `None`: every device.
    pub(crate) devices: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Remote {
    /// The SHA-256 of its token.
    pub(crate) token: [u8; 32],
    pub(crate) grant: Grant,
    pub(crate) address: IpAddr,
}

impl Remote {
    /// Whether nothing is kept from it that a client over the network may have at all.
    pub(crate) fn manages(&self) -> bool {
        self.grant.rights == Rights::Manage && self.grant.devices.is_none()
    }

    /// Whether the device exists for it.
    pub(crate) fn sees(&self, device: &str) -> bool {
        let devices = self.grant.devices.as_ref();
        devices.is_none_or(|devices| devices.iter().any(|id| id == device))
    }

    /// Whether `session.hello` lists the method.
    pub(crate) fn has_method(&self, name: &str) -> bool {
        self.may(METHODS, name).is_ok()
    }

    /// Whether it gets the event, when it is about a device it sees.
    pub(crate) fn has_event(&self, name: &str) -> bool {
        self.may(EVENTS, name).is_ok()
    }

    /// Refuses a call its token is not for. Looks at the call alone: the refusal says nothing about what exists.
    pub(crate) fn check(&self, call: &Call) -> Result<(), Failure> {
        self.may(METHODS, call.name())?;
        match call {
            Call::DeviceCall(params) => self.may(DEVICE_METHODS, &params.method)?,
            Call::DeviceSubscribe(params) => {
                for event in &params.events {
                    self.may(DEVICE_EVENTS, event)?;
                }
            }
            _ => {}
        }
        match manager_member(call) {
            Some(member) if !self.manages() => {
                Err(self.needs(Rights::Manage, &format!("`{member}`"), call.name()))
            }
            _ => Ok(()),
        }
    }

    fn may(&self, table: &[Row], name: &str) -> Result<(), Failure> {
        let never = |reason: &str| {
            let message = format!("not available over the network: {reason}");
            Err(fail(ErrorKind::NotPermitted, message).with_detail(name))
        };
        match table.iter().find(|(row, _)| *row == name) {
            Some((_, May::Never(reason))) => never(reason),
            None => never("nobody decided that it is"),
            Some((_, May::From(level, about))) => {
                if self.grant.rights < *level {
                    return Err(self.needs(*level, &format!("`{name}`"), name));
                }
                if self.grant.devices.is_some() && *about == About::All {
                    let message = "not about one device: a token for some devices cannot do this";
                    return Err(fail(ErrorKind::NotPermitted, message).with_detail(name));
                }
                Ok(())
            }
        }
    }

    /// The refusal of `what` in the method `name`, which needs `level`.
    pub(crate) fn needs(&self, level: Rights, what: &str, name: &str) -> Failure {
        let (level, ours) = (level.name(), self.grant.rights.name());
        let message = format!("{what} needs a token with the level `{level}`, not `{ours}`");
        fail(ErrorKind::NotPermitted, message).with_detail(name)
    }

    /// The client's `request_id` as the service and the device keep the answer to `call` under: another one for every
    /// token, and never one that a client on the pipe chose. The method is a part of it: a kept answer was cut to what
    /// its own method may tell, and another method must not hand it out.
    pub(crate) fn request_id(&self, id: &str, call: &Call) -> String {
        let nested = match call {
            Call::DeviceCall(params) => params.method.as_str(),
            _ => "",
        };
        let mut hasher = Sha256::new();
        hasher.update(self.token);
        for part in [call.name(), nested] {
            hasher.update((part.len() as u64).to_le_bytes());
            hasher.update(part.as_bytes());
        }
        hasher.update(id.as_bytes());
        format!("net-{}", hex(&hasher.finalize()[..24]))
    }
}

/// The member of a call that needs `manage` although its method does not: `force` works on a device another client
/// started, and `refresh` runs a virtual machine on the computer of the service.
fn manager_member(call: &Call) -> Option<&'static str> {
    match call {
        Call::DevicesStop(params) if params.force => Some("force"),
        Call::DevicesKill(params) if params.force => Some("force"),
        Call::DevicesSuspend(params) if params.force => Some("force"),
        Call::HostCheck(params) if params.refresh => Some("refresh"),
        _ => None,
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
