// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { DeviceSelector } from "./devices.js";

/** One saved snapshot. */
export interface SnapshotInfo {
  /** RFC 3339 time of saving. */
  created_at: string;
  /** Snapshot format version (`docs/snapshot.md`). */
  format_version: number;
  /** Whether the running Android is in it; a snapshot of the disk alone starts with a boot. */
  memory?: boolean;
  name: string;
  /** Why nothing can start from it (damaged, another format), for people; it can still be deleted. */
  problem?: string | null;
  size_bytes: number;
}

/** Result of `snapshot.list`. */
export interface SnapshotList {
  snapshots: SnapshotInfo[];
}

/**
 * Params of `snapshots.save`, `snapshots.load` and `snapshots.delete`: `force` is needed when another client created
 * the device.
 */
export interface SnapshotParams {
  device: DeviceSelector;
  force?: boolean;
  name: string;
}
