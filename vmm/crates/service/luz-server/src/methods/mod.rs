// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Dispatch of `lea/1` calls after `session.hello`; each group in its own module.

mod access;
mod create;
mod devices;
mod diagnose;
mod display;
mod google;
mod host;
mod import;
mod layer_names;
mod layers;
mod memory;
mod operators;
mod other;
mod prepare;
mod preparing;
mod proxies;
mod pull;
mod recipes;
mod refresh;
mod snapshots;
mod wishes;

use std::sync::Arc;

use luz_api::protocol::{Call, ErrorKind};
use luz_api::types::access::Rights;
use luz_api::types::common::Empty;
use luz_api::types::devices::Restart;
use luz_api::types::profiles::{ProfileInfo, ProfileList};
use luz_config::profile::Profile;
use luz_library::records::DeviceRecord;
use serde::Serialize;
use serde_json::Value;

pub(crate) use other::SERVER;

use crate::remote::Remote;
use crate::service::{Failure, Service, fail, find};

/// Who calls: the service, the client's name from `session.hello`, its connection and the request's id.
pub struct Context<'a> {
    pub service: &'a Arc<Service>,
    pub client: &'a str,
    pub client_id: u64,
    pub request_id: Option<&'a str>,
    /// A client over the network with what its token allows; `None`: on this computer, everything.
    pub(crate) remote: Option<&'a Remote>,
}

impl Context<'_> {
    /// The devices there are for the client, oldest first.
    fn records(&self) -> Vec<DeviceRecord> {
        let mut records = self.service.records();
        records.retain(|record| self.sees(&record.id));
        records
    }

    pub(crate) fn sees(&self, device: &str) -> bool {
        self.remote.is_none_or(|remote| remote.sees(device))
    }

    /// The device a selector names. One that is not for the client is left out before anything is compared, so it is
    /// answered like one that never was.
    pub(crate) fn resolve(&self, selector: &str) -> Result<DeviceRecord, Failure> {
        find(self.records(), selector)
    }

    /// Whether the client's token is below `manage`.
    pub(crate) fn limited(&self) -> Option<&Remote> {
        self.remote.filter(|remote| !remote.manages())
    }

    /// Fails when the client may not change or end the device. By its creator's name, unless `force`; a token below
    /// `manage` ends what it started itself: a client can say any name of itself.
    fn check_owner(&self, record: &DeviceRecord, force: bool, method: &str) -> Result<(), Failure> {
        let Some(remote) = self.limited() else {
            return self.service.check_owner(record, self.client, force);
        };
        if self.service.starters.is(&record.id, &remote.token) {
            return Ok(());
        }
        Err(remote.needs(Rights::Manage, "a device this token did not start", method))
    }
}

/// Methods this service implements (`session.hello` lists them): all of the contract.
pub fn implemented() -> Vec<String> {
    luz_api::protocol::METHODS
        .iter()
        .map(|entry| entry.name.to_string())
        .collect()
}

/// Runs one call; `session.hello` is answered by the connection itself.
pub fn dispatch(ctx: &Context, call: Call) -> Result<Value, Failure> {
    match call {
        Call::SessionHello(_) => Err(second_hello()),
        Call::ServiceInfo => json(other::service_info(ctx)),
        Call::ServiceShutdown(params) => empty(other::service_shutdown(ctx, &params)),
        Call::HostCheck(params) => json(host::check(ctx, &params)),
        Call::ImagesList => json(other::images_list(ctx)),
        Call::ImagesInfo(params) => json(other::images_info(ctx, &params.image.0)?),
        Call::ImagesImport(params) => json(import::import(ctx, params)?),
        Call::ImagesDelete(params) => empty(other::images_delete(ctx, &params.image.0)),
        Call::LayersList => json(layers::list(ctx)),
        Call::LayersAdd(params) => json(layers::add(ctx, params)?),
        Call::LayersDelete(params) => empty(layers::delete(ctx, &params.layer.0)),
        Call::LayersRefresh(params) => json(refresh::refresh(ctx, params)?),
        Call::LayersCheck(_) | Call::LayersBuild(_) | Call::LayersBuildCancel(_) => {
            recipes::dispatch(ctx, call)
        }
        Call::DevicesList => json(devices::list(ctx)),
        Call::DevicesGet(params) => json(devices::get(ctx, &params.device.0)?),
        Call::DevicesCreate(params) => json(create::create(ctx, params)?),
        Call::DevicesUpdate(params) => json(devices::update(ctx, params)?),
        Call::DevicesDelete(params) => empty(devices::delete(ctx, params)),
        Call::DevicesClone(params) => json(create::clone(ctx, params)?),
        Call::DevicesStart(params) => json(devices::start(ctx, &params)?),
        Call::DevicesStop(params) => json(devices::stop(ctx, params)?),
        Call::DevicesKill(params) => json(devices::kill(ctx, params)?),
        Call::DevicesDiagnose(params) => json(diagnose::diagnose(ctx, &params)?),
        Call::DevicesSuspend(_)
        | Call::SnapshotsList(_)
        | Call::SnapshotsSave(_)
        | Call::SnapshotsLoad(_)
        | Call::SnapshotsDelete(_) => snapshots::dispatch(ctx, call),
        Call::DeviceCall(params) => other::device_call(ctx, params),
        Call::DeviceSubscribe(params) => empty(other::device_subscribe(ctx, &params)),
        Call::DeviceEndpoint(params) => json(other::device_endpoint(ctx, &params.device.0)?),
        Call::StreamStart(params) => json(ctx.service.streams.start(ctx, params)?),
        Call::StreamStop(params) => empty(ctx.service.streams.stop(ctx, &params)),
        Call::StreamList => json(ctx.service.streams.list(ctx)),
        Call::CatalogList(_)
        | Call::ImagesPull(_)
        | Call::RuntimeList
        | Call::RuntimePull(_)
        | Call::PullCancel(_) => pull::dispatch(ctx, call),
        Call::NetworkOperators(params) => json(operators::list(&params)?),
        Call::ProfilesList => json(profiles()),
        Call::ImagesPrepare(_) | Call::ImagesPrepareCancel(_) | Call::ImagesPreparedDelete(_) => {
            prepare::dispatch(ctx, call)
        }
        Call::ProxiesList
        | Call::ProxiesAdd(_)
        | Call::ProxiesImport(_)
        | Call::ProxiesUpdate(_)
        | Call::ProxiesDelete(_)
        | Call::ProxiesCheck(_)
        | Call::ProxiesRotate(_) => proxies::dispatch(ctx, call),
        Call::AccessList => json(access::list(ctx)),
        Call::AccessAdd(params) => json(access::add(ctx, &params)?),
        Call::AccessRemove(params) => empty(access::remove(ctx, &params.name.0)),
        Call::AccessSetNetwork(params) => json(access::set_network(ctx, &params)?),
    }
}

fn second_hello() -> Failure {
    let message = "session.hello was already sent";
    fail(ErrorKind::InvalidRequest, message)
}

fn profiles() -> ProfileList {
    ProfileList {
        profiles: Profile::ALL.map(ProfileInfo::from).to_vec(),
    }
}

/// The service starts a device again on its own (ADR 0021), as the client that started it first.
pub(crate) fn restart(
    service: &Arc<Service>,
    record: &DeviceRecord,
    started_by: &str,
    restart: Restart,
) -> Result<(), Failure> {
    let ctx = Context {
        service,
        client: started_by,
        client_id: 0,
        request_id: None,
        remote: None,
    };
    devices::launch(&ctx, record, Some(restart), false)
}

fn json(value: impl Serialize) -> Result<Value, Failure> {
    serde_json::to_value(value).map_err(|e| fail(ErrorKind::InternalError, e.to_string()))
}

fn empty(result: Result<(), Failure>) -> Result<Value, Failure> {
    result.and_then(|()| json(Empty {}))
}
