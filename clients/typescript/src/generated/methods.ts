// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type {
  AccessList,
  Empty,
  NetworkAccess,
  NetworkChoice,
  TokenAdded,
  TokenRequest,
  TokenTarget,
} from "./access.js";
import type {
  CallParams,
  CloneParams,
  CreateParams,
  DeviceAction,
  DeviceBootProgress,
  DeviceEvent,
  DeviceGraphics,
  DeviceHealth,
  DeviceInfo,
  DeviceList,
  DeviceRemoved,
  DeviceTarget,
  DiagnoseParams,
  Diagnosis,
  EndpointInfo,
} from "./devices.js";
import type { LaunchParams, StateChange, StopParams, SubscribeParams, UpdateParams } from "./devices-2.js";
import type {
  Catalog,
  CatalogParams,
  PullProgress,
  PullRuntimeParams,
  PullTarget,
  RuntimeInfo,
  RuntimeList,
} from "./downloads.js";
import type { CheckParams, HostCheck } from "./host.js";
import type {
  ImageInfo,
  ImageList,
  ImageRemoved,
  ImageTarget,
  ImportParams,
  ImportProgress,
  PrepareParams,
  PrepareProgress,
  PullImageParams,
} from "./images.js";
import type {
  AddParams,
  AddProgress,
  BuildParams,
  BuildTarget,
  LayerInfo,
  LayerList,
  LayerRemoved,
  LayerTarget,
  RecipeParams,
  RecipeReport,
  RefreshParams,
} from "./layers.js";
import type { OperatorList, OperatorParams } from "./network.js";
import type { ProfileList } from "./profiles.js";
import type {
  AddProxyParams,
  CheckProxyParams,
  DeleteProxyParams,
  ImportProxiesParams,
  ImportedProxies,
  ProxyCheck,
  ProxyInfo,
  ProxyList,
  RotateProxyParams,
  UpdateProxyParams,
} from "./proxies.js";
import type { ServiceInfo, ShutdownParams } from "./service.js";
import type { HelloParams, HelloResult } from "./session.js";
import type { SnapshotInfo, SnapshotList, SnapshotParams } from "./snapshots.js";
import type { StartParams, StreamInfo, StreamList, StreamTarget } from "./stream.js";

/** The API version of the schema these types come from. */
export const API_VERSION = "1.9";

/** Every version the client speaks, oldest first; the service picks the highest it has. */
export const API_VERSIONS: readonly string[] = ["1.0", "1.1", "1.2", "1.3", "1.4", "1.5", "1.6", "1.7", "1.8", "1.9"];

/** Every method: its params (`undefined`: none) and its result. */
export interface Methods {
  "access.add": { params: TokenRequest; result: TokenAdded };
  "access.list": { params: undefined; result: AccessList };
  "access.remove": { params: TokenTarget; result: Empty };
  "access.set_network": { params: NetworkChoice; result: NetworkAccess };
  "catalog.list": { params: CatalogParams; result: Catalog };
  "device.call": { params: CallParams; result: unknown };
  "device.endpoint": { params: DeviceTarget; result: EndpointInfo };
  "device.subscribe": { params: SubscribeParams; result: Empty };
  "devices.clone": { params: CloneParams; result: DeviceInfo };
  "devices.create": { params: CreateParams; result: DeviceInfo };
  "devices.delete": { params: DeviceAction; result: Empty };
  "devices.diagnose": { params: DiagnoseParams; result: Diagnosis };
  "devices.get": { params: DeviceTarget; result: DeviceInfo };
  "devices.kill": { params: DeviceAction; result: DeviceInfo };
  "devices.list": { params: undefined; result: DeviceList };
  "devices.start": { params: LaunchParams; result: DeviceInfo };
  "devices.stop": { params: StopParams; result: DeviceInfo };
  "devices.suspend": { params: DeviceAction; result: DeviceInfo };
  "devices.update": { params: UpdateParams; result: DeviceInfo };
  "host.check": { params: CheckParams; result: HostCheck };
  "images.delete": { params: ImageTarget; result: Empty };
  "images.import": { params: ImportParams; result: ImageInfo };
  "images.info": { params: ImageTarget; result: ImageInfo };
  "images.list": { params: undefined; result: ImageList };
  "images.prepare": { params: PrepareParams; result: ImageInfo };
  "images.prepare_cancel": { params: ImageTarget; result: Empty };
  "images.prepared_delete": { params: ImageTarget; result: Empty };
  "images.pull": { params: PullImageParams; result: ImageInfo };
  "layers.add": { params: AddParams; result: LayerInfo };
  "layers.build": { params: BuildParams; result: LayerInfo };
  "layers.build_cancel": { params: BuildTarget; result: Empty };
  "layers.check": { params: RecipeParams; result: RecipeReport };
  "layers.delete": { params: LayerTarget; result: Empty };
  "layers.list": { params: undefined; result: LayerList };
  "layers.refresh": { params: RefreshParams; result: LayerInfo };
  "network.operators": { params: OperatorParams; result: OperatorList };
  "profiles.list": { params: undefined; result: ProfileList };
  "proxies.add": { params: AddProxyParams; result: ProxyInfo };
  "proxies.check": { params: CheckProxyParams; result: ProxyCheck };
  "proxies.delete": { params: DeleteProxyParams; result: Empty };
  "proxies.import": { params: ImportProxiesParams; result: ImportedProxies };
  "proxies.list": { params: undefined; result: ProxyList };
  "proxies.rotate": { params: RotateProxyParams; result: ProxyCheck };
  "proxies.update": { params: UpdateProxyParams; result: ProxyInfo };
  "pull.cancel": { params: PullTarget; result: Empty };
  "runtime.list": { params: undefined; result: RuntimeList };
  "runtime.pull": { params: PullRuntimeParams; result: RuntimeInfo };
  "service.info": { params: undefined; result: ServiceInfo };
  "service.shutdown": { params: ShutdownParams; result: Empty };
  "session.hello": { params: HelloParams; result: HelloResult };
  "snapshots.delete": { params: SnapshotParams; result: Empty };
  "snapshots.list": { params: DeviceTarget; result: SnapshotList };
  "snapshots.load": { params: SnapshotParams; result: DeviceInfo };
  "snapshots.save": { params: SnapshotParams; result: SnapshotInfo };
  "stream.list": { params: undefined; result: StreamList };
  "stream.start": { params: StartParams; result: StreamInfo };
  "stream.stop": { params: StreamTarget; result: Empty };
}

/** Every event and its payload. */
export interface Events {
  "device.added": DeviceInfo;
  "device.boot_progress": DeviceBootProgress;
  "device.event": DeviceEvent;
  "device.graphics": DeviceGraphics;
  "device.health": DeviceHealth;
  "device.removed": DeviceRemoved;
  "device.state": StateChange;
  "device.updated": DeviceInfo;
  "image.added": ImageInfo;
  "image.import_progress": ImportProgress;
  "image.prepare_progress": PrepareProgress;
  "image.removed": ImageRemoved;
  "image.updated": ImageInfo;
  "layer.add_progress": AddProgress;
  "layer.added": LayerInfo;
  "layer.removed": LayerRemoved;
  "proxy.changed": Empty;
  "pull.progress": PullProgress;
  "stream.state": StreamInfo;
}

/** Methods whose request carries `params`: an empty object when the caller gives none. */
export const METHODS_WITH_PARAMS: ReadonlySet<string> = new Set([
  "access.add",
  "access.remove",
  "access.set_network",
  "catalog.list",
  "device.call",
  "device.endpoint",
  "device.subscribe",
  "devices.clone",
  "devices.create",
  "devices.delete",
  "devices.diagnose",
  "devices.get",
  "devices.kill",
  "devices.start",
  "devices.stop",
  "devices.suspend",
  "devices.update",
  "host.check",
  "images.delete",
  "images.import",
  "images.info",
  "images.prepare",
  "images.prepare_cancel",
  "images.prepared_delete",
  "images.pull",
  "layers.add",
  "layers.build",
  "layers.build_cancel",
  "layers.check",
  "layers.delete",
  "layers.refresh",
  "network.operators",
  "proxies.add",
  "proxies.check",
  "proxies.delete",
  "proxies.import",
  "proxies.rotate",
  "proxies.update",
  "pull.cancel",
  "runtime.pull",
  "service.shutdown",
  "session.hello",
  "snapshots.delete",
  "snapshots.list",
  "snapshots.load",
  "snapshots.save",
  "stream.start",
  "stream.stop",
]);
