// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

/** Guest architecture of the board. */
export type Arch =
  /** x86_64 board on Windows Hypervisor Platform. */
  | "x86_64"
  /** arm64 board on Hypervisor.framework. */
  | "arm64";

/** Result of `catalog.list`: the newest release's catalog, verified. */
export interface Catalog {
  /** `dev` or `stable`. */
  channel: string;
  /** When the service downloaded it, Unix time in milliseconds. */
  fetched_at_ms: number;
  items: CatalogItem[];
  /** The release's version (tag `v<release>`). */
  release: string;
  /** The download source the catalog came from (the setting `download.source`). */
  source: string;
}

/** One runtime pack or image a release carries. */
export interface CatalogItem {
  /** Android release of an image (`17`). */
  android?: string | null;
  api_level?: number | null;
  /** Host arch of a runtime pack, guest arch of an image. */
  arch: Arch;
  description?: string;
  /** What a pull downloads. */
  download_bytes: number;
  id: string;
  /** This version is installed. */
  installed: boolean;
  kind: PackKind;
  /** Host OS of a runtime pack. */
  os?: HostOs | null;
  /** Lowest runtime version an image needs. */
  requires_runtime?: string | null;
  /** Size once installed. */
  size_bytes: number;
  version: string;
}

/** Params of `catalog.list`. */
export interface CatalogParams {
  /** Download the catalog again instead of the one kept since the last call. */
  refresh?: boolean;
}

/** Host operating system. */
export type HostOs = "windows" | "macos";

/** What a catalog item installs. */
export type PackKind =
  /** A runtime pack: `luzvm` and its helpers for one host. */
  | "runtime"
  /** An Android image. */
  | "image";

/** Payload of `pull.progress`: at most twice a second and on every stage change. */
export interface PullProgress {
  /** Bytes done of the stage: downloaded in `download`, written in `unpack`. */
  bytes: number;
  /** `<id>@<version>`. */
  item: string;
  kind: PackKind;
  percent: number;
  /** `manifest`, `download`, `unpack`, `install`. */
  stage: string;
  total: number;
}

/** Params of `runtime.pull`. */
export interface PullRuntimeParams {
  /** A version the newest catalog lists; absent: its newest runtime pack for this host. */
  version?: string | null;
}

/** Params of `pull.cancel`. */
export interface PullTarget {
  /** The pull's item as `pull.progress` names it (`android-17-x86_64-luz@2026.12.6`). */
  item: string;
}

/** The runtime pack devices start with now; a running device keeps the one it started with. */
export interface RuntimeInUse {
  origin: RuntimeOrigin;
  /** Its folder; empty for a token below `manage` (1.9). */
  path: string;
  /** Absent when the folder has no `pack.json`. */
  version?: string | null;
}

/** One installed runtime pack. */
export interface RuntimeInfo {
  /** `runtime-<os>-<arch>`. */
  id: string;
  /** Devices start with this pack now. */
  in_use: boolean;
  /** When it was installed, Unix time in milliseconds. */
  installed_at_ms: number;
  /** Its folder (`<data>/runtime-packs/<version>`); empty for a token below `manage` (1.9). */
  path: string;
  size_bytes: number;
  version: string;
}

/** Result of `runtime.list`: newest first. */
export interface RuntimeList {
  /** Absent when no runtime pack is installed or named: devices cannot start. */
  in_use?: RuntimeInUse | null;
  runtimes: RuntimeInfo[];
}

/** Where the runtime pack in use comes from. */
export type RuntimeOrigin =
  /** The newest installed pack. */
  | "installed"
  /** The setting `crosvm`. */
  | "settings"
  /** A development checkout's own build. */
  | "development";
