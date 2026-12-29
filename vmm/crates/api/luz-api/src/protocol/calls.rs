// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! `lea/1` 1.9 methods (`docs/api.md`, "Methods"): the `Call` enum and its schema table.

use luz_control::wire_catalog;
use serde_json::Value;

use crate::types::access::{
    AccessList, NetworkAccess, NetworkChoice, TokenAdded, TokenRequest, TokenTarget,
};
use crate::types::catalog::{
    Catalog, CatalogParams, PullImageParams, PullRuntimeParams, PullTarget, RuntimeInfo,
    RuntimeList,
};
use crate::types::common::{DeviceAction, DeviceTarget, Empty, ImageTarget};
use crate::types::device::{CallParams, EndpointInfo, SubscribeParams};
use crate::types::devices::{
    CloneParams, CreateParams, DeviceInfo, DeviceList, LaunchParams, StopParams, UpdateParams,
};
use crate::types::diagnose::{DiagnoseParams, Diagnosis};
use crate::types::host::{CheckParams, HostCheck};
use crate::types::images::{ImageInfo, ImageList, ImportParams, PrepareParams};
use crate::types::layers::{AddParams, LayerInfo, LayerList, LayerTarget, RefreshParams};
use crate::types::network::{OperatorList, OperatorParams};
use crate::types::profiles::ProfileList;
use crate::types::proxies::{
    AddProxyParams, CheckProxyParams, DeleteProxyParams, ImportProxiesParams, ImportedProxies,
    ProxyCheck, ProxyInfo, ProxyList, RotateProxyParams, UpdateProxyParams,
};
use crate::types::recipes::{BuildParams, BuildTarget, RecipeParams, RecipeReport};
use crate::types::session::{HelloParams, HelloResult, ServiceInfo, ShutdownParams};
use crate::types::snapshots::{SnapshotInfo, SnapshotList, SnapshotParams};
use crate::types::stream::{StartParams, StreamInfo, StreamList, StreamTarget};

wire_catalog! {
    /// A method call: the `method` and `params` members of a request.
    enum Call, table METHODS {
        "session.hello" => SessionHello(HelloParams) -> HelloResult;

        "service.info" => ServiceInfo -> ServiceInfo;
        "service.shutdown" => ServiceShutdown(ShutdownParams) -> Empty;

        "host.check" => HostCheck(CheckParams) -> HostCheck;

        "images.list" => ImagesList -> ImageList;
        "images.info" => ImagesInfo(ImageTarget) -> ImageInfo;
        "images.import" => ImagesImport(ImportParams) -> ImageInfo;
        "images.delete" => ImagesDelete(ImageTarget) -> Empty;

        "layers.list" => LayersList -> LayerList;
        "layers.add" => LayersAdd(AddParams) -> LayerInfo;
        "layers.delete" => LayersDelete(LayerTarget) -> Empty;
        "layers.refresh" => LayersRefresh(RefreshParams) -> LayerInfo;
        "layers.check" => LayersCheck(RecipeParams) -> RecipeReport;
        "layers.build" => LayersBuild(BuildParams) -> LayerInfo;
        "layers.build_cancel" => LayersBuildCancel(BuildTarget) -> Empty;

        "devices.list" => DevicesList -> DeviceList;
        "devices.get" => DevicesGet(DeviceTarget) -> DeviceInfo;
        "devices.create" => DevicesCreate(CreateParams) -> DeviceInfo;
        "devices.update" => DevicesUpdate(UpdateParams) -> DeviceInfo;
        "devices.delete" => DevicesDelete(DeviceAction) -> Empty;
        "devices.clone" => DevicesClone(CloneParams) -> DeviceInfo;
        "devices.start" => DevicesStart(LaunchParams) -> DeviceInfo;
        "devices.stop" => DevicesStop(StopParams) -> DeviceInfo;
        "devices.kill" => DevicesKill(DeviceAction) -> DeviceInfo;
        "devices.diagnose" => DevicesDiagnose(DiagnoseParams) -> Diagnosis;
        "devices.suspend" => DevicesSuspend(DeviceAction) -> DeviceInfo;

        "snapshots.list" => SnapshotsList(DeviceTarget) -> SnapshotList;
        "snapshots.save" => SnapshotsSave(SnapshotParams) -> SnapshotInfo;
        "snapshots.load" => SnapshotsLoad(SnapshotParams) -> DeviceInfo;
        "snapshots.delete" => SnapshotsDelete(SnapshotParams) -> Empty;

        "device.call" => DeviceCall(CallParams) -> Value;
        "device.subscribe" => DeviceSubscribe(SubscribeParams) -> Empty;
        "device.endpoint" => DeviceEndpoint(DeviceTarget) -> EndpointInfo;

        "stream.start" => StreamStart(StartParams) -> StreamInfo;
        "stream.stop" => StreamStop(StreamTarget) -> Empty;
        "stream.list" => StreamList -> StreamList;

        "catalog.list" => CatalogList(CatalogParams) -> Catalog;
        "images.pull" => ImagesPull(PullImageParams) -> ImageInfo;
        "runtime.list" => RuntimeList -> RuntimeList;
        "runtime.pull" => RuntimePull(PullRuntimeParams) -> RuntimeInfo;
        "pull.cancel" => PullCancel(PullTarget) -> Empty;

        "network.operators" => NetworkOperators(OperatorParams) -> OperatorList;
        "profiles.list" => ProfilesList -> ProfileList;

        "images.prepare" => ImagesPrepare(PrepareParams) -> ImageInfo;
        "images.prepare_cancel" => ImagesPrepareCancel(ImageTarget) -> Empty;
        "images.prepared_delete" => ImagesPreparedDelete(ImageTarget) -> Empty;

        "proxies.list" => ProxiesList -> ProxyList;
        "proxies.add" => ProxiesAdd(AddProxyParams) -> ProxyInfo;
        "proxies.import" => ProxiesImport(ImportProxiesParams) -> ImportedProxies;
        "proxies.update" => ProxiesUpdate(UpdateProxyParams) -> ProxyInfo;
        "proxies.delete" => ProxiesDelete(DeleteProxyParams) -> Empty;
        "proxies.check" => ProxiesCheck(CheckProxyParams) -> ProxyCheck;
        "proxies.rotate" => ProxiesRotate(RotateProxyParams) -> ProxyCheck;

        "access.list" => AccessList -> AccessList;
        "access.add" => AccessAdd(TokenRequest) -> TokenAdded;
        "access.remove" => AccessRemove(TokenTarget) -> Empty;
        "access.set_network" => AccessSetNetwork(NetworkChoice) -> NetworkAccess;
    }
}
