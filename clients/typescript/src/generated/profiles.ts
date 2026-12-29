// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type {
  CpuConfig,
  DiskConfig,
  DisplayConfig,
  GpuConfig,
  MemoryConfig,
  OptionalDevices,
  PowerMode,
  Profile,
} from "./config.js";

/** One profile. */
export interface ProfileInfo {
  /** The most virtual processors a device of the profile may have. */
  cpu_limit: number;
  defaults: ProfileValues;
  /** `luz-config` `profile`. */
  id: Profile;
}

/** Result of `profiles.list`, from the least demanding profile. */
export interface ProfileList {
  profiles: ProfileInfo[];
}

/** The profile's values as members of `luz-config`: a client puts them into a new device's configuration as they are. */
export interface ProfileValues {
  cpu: CpuConfig;
  devices: OptionalDevices;
  disks: DiskConfig;
  display: DisplayConfig;
  gpu: GpuConfig;
  memory: MemoryConfig;
  power_mode: PowerMode;
}
