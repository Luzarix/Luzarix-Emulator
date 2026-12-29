// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { Arch, HostOs } from "./downloads.js";

/** How many devices the user has and how many run. */
export interface DeviceCounts {
  running: number;
  total: number;
}

/** The host the service runs on. */
export interface HostInfo {
  arch: Arch;
  /** Whether the hypervisor can run a device now (the readiness check's verdict). */
  hypervisor_ready: boolean;
  os: HostOs;
}

/** One thing that keeps devices from starting (1.8). */
export interface Problem {
  /**
   * `runtime_program` (no `luzvm`), `runtime_pack` (no runtime pack: `runtime.pull` installs one),
   * `images_folder` (no images folder: `images.pull` and `images.import` create it), and of the computer itself (1.9)
   * `virtualization_off`, `hypervisor_feature`, `hypervisor_idle`. Unknown ids are shown by their message.
   */
  id: string;
  /** For people, in English. */
  message: string;
}

/** Result of `service.info`. */
export interface ServiceInfo {
  /** Clients connected now, this one included. */
  clients: number;
  /** The user's data folder: devices, images, settings, logs. Empty for a token below `manage` (1.9). */
  data_dir: string;
  devices: DeviceCounts;
  host: HostInfo;
  /**
   * The folder images are installed into, one folder per image id (1.8); empty from an older service and for a token
   * below `manage`.
   */
  images_dir?: string;
  /** What is missing for devices to start (1.8); empty: they can. An older service leaves it out. */
  problems?: Problem[];
  /** What runs the devices: `luzvm`. */
  runtime: string;
  /** Service name and version (`luzd/0.1.0`). */
  server: string;
  /** When the service started, Unix time in milliseconds. */
  started_at_ms: number;
  /** API versions the service speaks. */
  versions: string[];
}

/** Params of `service.shutdown`. */
export interface ShutdownParams {
  /** Stop every running device first; without it the call fails with `busy` while devices run. */
  stop_devices?: boolean;
}
