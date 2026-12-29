// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { Profile } from "./config.js";
import type { GpuInfo } from "./devices.js";

/** What limits the number of devices (1.9). */
export type Bound =
  | "memory" | "processor" | "graphics_memory"
  /** Free space on the disk of the data folder. */
  | "disk";

/** Params of `host.check`. */
export interface CheckParams {
  /** Run every check again; otherwise the service answers with its last result. */
  refresh?: boolean;
}

/** One check of `host.check`. */
export interface CheckRow {
  /** What the user can do about it. */
  hint?: string | null;
  /** `hypervisor.present`, `hypervisor.functional`, `gpu.vulkan`. */
  id: string;
  /** One line, in English. */
  message: string;
  status: CheckStatus;
}

/** Outcome of one check. */
export type CheckStatus =
  | "ok"
  /** Devices work, slower or with less. */
  | "warning"
  /** Devices cannot start. */
  | "blocker"
  /** The check could not run. */
  | "unknown";

/** Video memory of a GPU, MB. */
export interface GpuMemory {
  /** The budget Windows gives a new process now (the dedicated memory less the other programs' use). */
  available_mb?: number | null;
  /** Its dedicated memory. */
  total_mb: number;
}

/** Outcome of starting gfxstream on the chosen GPU. */
export interface GpuProbe {
  /** The result is the one kept for this GPU, driver and runtime, not a new run. */
  cached: boolean;
  /** Why it failed: gfxstream's last error lines, or a failed device start recorded for this driver. */
  error?: string | null;
  /** How long the start took. */
  ms: number;
  ok: boolean;
}

/** Graphics tier of the host. */
export type GpuTier =
  /** A GPU renders the devices. */
  | "vulkan"
  /** There is a GPU, but devices draw on the processor (an old or known-bad driver, a failed check). */
  | "compat"
  /** No GPU with Vulkan, or a runtime without the GPU backend: devices draw on the processor. */
  | "software";

/** Result of `host.check`. */
export interface HostCheck {
  /** Unix time in milliseconds of the run this result comes from. */
  checked_at_ms: number;
  /** One row per check, for people. */
  checks: CheckRow[];
  /**
   * The encoder each codec of a screen stream gets with `auto` graphics, the best codec first (1.9). Each was tried with
   * a picture; a codec that is missing cannot be sent.
   */
  encoders?: VideoEncoder[];
  gpu: HostGpu;
  /** 1.9: how many devices this computer runs (ADR 0046); absent when the system does not say its memory. */
  limits?: HostLimits | null;
}

/** What `auto` graphics gives on this host. */
export interface HostGpu {
  /** Index in `gpus` of the device `auto` renders on. */
  chosen?: number | null;
  /** Every Vulkan device of the host, in the Vulkan loader's order. */
  gpus: GpuInfo[];
  /** Video memory of the chosen device; `auto` uses the GPU only with 256 MB or more available. */
  memory?: GpuMemory | null;
  /** The functional check of the chosen device: gfxstream started on it. */
  probe?: GpuProbe | null;
  /** Why this tier, in English. */
  reason: string;
  tier: GpuTier;
}

/** What this computer has, and what a device of each profile gets here (1.9, ADR 0046). */
export interface HostLimits {
  /** Free on the disk of the data folder. */
  data_free_mib: number;
  /** The writing speed of that disk, from the last `host.check` with `refresh`. */
  disk_write_mib_s?: number | null;
  memory_mib: number;
  /** Those of the fastest class, on a processor that has more than one. */
  performance_processors?: number | null;
  /** Logical processors. */
  processors: number;
  profiles: ProfileLimit[];
}

/** One profile on this computer (1.9). */
export interface ProfileLimit {
  /** What runs out first. */
  bound_by: Bound;
  /** The size a device of the profile gets when it is created here. */
  cpus: number;
  /** How many such devices run at once before the computer gets slow. */
  fits_at_once: number;
  memory_mib: number;
  profile: Profile;
}

/** How a picture is encoded (1.9). */
export type VideoCodec =
  /** H.264 Main: every player knows it. */
  | "h264"
  /** HEVC Main. */
  | "hevc"
  /** AV1 Main. */
  | "av1";

/** An encoder of this computer (1.9). */
export interface VideoEncoder {
  codec: VideoCodec;
  hardware: boolean;
  name: string;
}
