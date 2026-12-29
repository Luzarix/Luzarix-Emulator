// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { DeviceConfig } from "./config.js";
import type { HealthIssue, NoticeKind, TraceParams, VmGraphics, VmRestored } from "./devices-2.js";

/** The stage of the guest's boot (LVMP 1.4 `vm.boot_progress`). */
export interface BootProgress {
  elapsed_ms: number;
  /** The boot time expected on this host, from earlier boots. */
  expected_ms: number;
  percent: number;
  /** LVMP stage: `vm`, `kernel`, `init`, `system`, `zygote`, `graphics`, `framework`, `completed`. */
  stage: string;
}

/**
 * Params of `device.call`: one LVMP method of a running device. Its params and result are those of
 * `x-lvmp-methods` in `docs/lvmp.schema.json`; LVMP errors come back with their kinds.
 */
export interface CallParams {
  device: DeviceSelector;
  /** LVMP method (`input.touch`, `display.frames`, `battery.set`); `session.hello` is the service's own. */
  method: string;
  /** LVMP params; absent for methods without params. */
  params?: unknown;
}

/**
 * Params of `devices.clone`: a stopped device copied under a new name with its own identity
 * (Android ID, serial, per-app ids reset at the first boot).
 */
export interface CloneParams {
  device: DeviceSelector;
  labels?: Record<string, string>;
  name: DeviceName;
}

/** Params of `devices.create`. */
export interface CreateParams {
  config: DeviceConfig;
  labels?: Record<string, string>;
  name: DeviceName;
  /**
   * 1.9: `false`: start from the plain image even when it is prepared; default `true` (`docs/api.md`, "Prepared
   * images").
   */
  prepared?: boolean | null;
}

/** Params of the methods that change or end a device: `force` is needed when another client created it. */
export interface DeviceAction {
  device: DeviceSelector;
  force?: boolean;
}

/** Payload of `device.boot_progress`: on every stage and twice a second while the device boots. */
export interface DeviceBootProgress {
  /** Device id. */
  device: string;
  elapsed_ms: number;
  expected_ms: number;
  percent: number;
  /** As `BootProgress`. */
  stage: string;
}

/** Payload of `device.event`: one LVMP event of a subscribed device. */
export interface DeviceEvent {
  /** Device id. */
  device: string;
  /** LVMP event name. */
  event: string;
  /** LVMP payload (`x-lvmp-events`). */
  params: unknown;
}

/** Payload of `device.graphics` (1.4): how a starting instance draws, once per start; `fallback` is a notice. */
export interface DeviceGraphics {
  /** Device id. */
  device: string;
  graphics: VmGraphics;
}

/**
 * Payload of `device.health` (1.2): one issue of a running device with its count so far (LVMP 1.6
 * `vm.health_issue`).
 */
export interface DeviceHealth {
  /** Device id. */
  device: string;
  issue: HealthIssue;
}

/** One device as every client sees it. */
export interface DeviceInfo {
  /** 127.0.0.1 port of the device's ADB bridge, assigned at creation from the service's range and kept. */
  adb_port: number;
  /** Duration of the last completed boot. */
  boot_ms?: number | null;
  /**
   * The device's settings (`docs/config.md`); 1.9: for a token below `manage` without the user name and the password of
   * its proxy.
   */
  config: DeviceConfig;
  /** Unix time in milliseconds. */
  created_at_ms: number;
  /** Name of the client that created it (`luzarix-manager`, `luzctl`, `luzarix-engine`). */
  creator: string;
  /** Why the last start failed or the device stopped on its own; cleared by the next start. */
  error?: string | null;
  /**
   * 1.4: how the running instance draws (LVMP 1.8 `vm.status` `graphics`, ADR 0018); kept after a stop until
   * the next start.
   */
  graphics?: VmGraphics | null;
  /**
   * 1.2: trouble inside Android since the running instance started (LVMP 1.6 `vm.health`), the most recent
   * first; cleared by the next start.
   */
  health?: HealthIssue[];
  /** UUID, fixed for the device's life. */
  id: string;
  labels?: Record<string, string>;
  name: DeviceName;
  /** 1.9: what a person should know about the running instance (ADR 0046); goes with it. */
  notices?: DeviceNotice[];
  /** 1.9: made from its image's prepared disk (ADR 0029): its first start skips the work of a first start. */
  prepared?: boolean;
  /** While `booting`: how far the boot is. */
  progress?: BootProgress | null;
  /** 1.9: the running instance found a saved state at its start: whether Android went on from it, or why it booted. */
  restored?: VmRestored | null;
  /** Name of the client that started the running instance. */
  started_by?: string | null;
  state: DeviceState;
  /** 1.9: with `stopped`: suspended (`devices.suspend`, a loaded snapshot); the next start goes on from there. */
  suspended?: boolean;
}

/** Result of `devices.list`. */
export interface DeviceList {
  devices: DeviceInfo[];
}

/**
 * A device's name: unique among the user's devices (ignoring case), 1–64 characters, no control
 * characters, no space at either end.
 */
export type DeviceName = string;

/** Something about a running device that is no error (1.9, ADR 0046). */
export interface DeviceNotice {
  kind: NoticeKind;
  /** One line, in English. */
  message: string;
}

/** Payload of `device.removed`. */
export interface DeviceRemoved {
  /** Name of the client that deleted it. */
  by: string;
  /** Device id. */
  device: string;
}

/** A device by its id (UUID) or by its name; an id is matched first. */
export type DeviceSelector = string;

/** Lifecycle state of a device. */
export type DeviceState =
  | "stopped" | "stopping"
  /** The runtime is starting; the VM has not booted the kernel yet. */
  | "starting"
  /** The guest boots (`progress`). */
  | "booting"
  /** Android has booted; `device.call` works. */
  | "running";

/** Params of the methods that only name a device. */
export interface DeviceTarget {
  device: DeviceSelector;
}

/** Params of `devices.diagnose`. */
export interface DiagnoseParams {
  device: DeviceSelector;
  /**
   * Put the newest minidump of a crash in. It is memory of the crashed process and can hold whatever the device
   * had in it.
   */
  memory?: boolean;
  /** Record what the running device does (LVMP `agent.trace`) and put it in; the call takes that much longer. */
  trace?: TraceParams | null;
}

/**
 * Result of `devices.diagnose`: a zip on the computer of the service, and what is in it. The service sends it nowhere
 * and keeps the newest ten.
 */
export interface Diagnosis {
  files: DiagnosisFile[];
  /** What there is but is not, or not whole, in the zip. */
  left_out: DiagnosisGap[];
  /** Absolute path of the zip. */
  path: string;
  size_bytes: number;
}

/** One file of the zip. */
export interface DiagnosisFile {
  /** Its name in the zip (`logs/logcat.log`). */
  name: string;
  /** Before it was packed. */
  size_bytes: number;
}

/** Something that is not in the zip. */
export interface DiagnosisGap {
  name: string;
  /** Why, in English. */
  reason: string;
}

/**
 * Result of `device.endpoint`: the device's own LVMP endpoint for a client that needs the lowest latency.
 * The client opens it and starts with LVMP `session.hello`; the endpoint lives while the device runs.
 */
export interface EndpointInfo {
  /** Named pipe (`\\.\pipe\luzarix-vm-<id>`) or Unix socket path. */
  lvmp: string;
  /** LVMP versions the device's runtime speaks. */
  lvmp_versions: string[];
}

/** One Vulkan device of the host. */
export interface GpuInfo {
  device_id: number;
  /** Driver version as its vendor writes it (`610.88` for NVIDIA). */
  driver: string;
  /** A known problem of this driver (the runtime's list); `auto` does not use the device. */
  issue?: string | null;
  kind: GpuKind;
  /** The adapter's LUID (`0x…`), where the driver reports one: shared textures live on it. */
  luid?: string | null;
  name: string;
  /** The driver can share frames as D3D11 textures (external memory and semaphores, ADR 0017). */
  texture_frames: boolean;
  /** PCI vendor and device id. */
  vendor_id: number;
  /** Vulkan version of the driver (`1.4.341`). */
  vulkan: string;
}

/** Kind of a Vulkan device (`VkPhysicalDeviceType`). */
export type GpuKind = "integrated" | "discrete" | "virtual" | "cpu" | "other";

/** What a device's settings ask for (`luz-config` `gpu.mode`). */
export type GraphicsChoice =
  | "gpu" | "host-cpu" | "guest-cpu"
  /** The GPU when the host can render the guest, otherwise the processor. */
  | "auto";

/** What a running device draws with. */
export type GraphicsMode =
  /** The host GPU renders (gfxstream on the host's Vulkan driver). */
  | "gpu"
  /** SwiftShader on the host renders the same stream. */
  | "host-cpu"
  /** SwiftShader in the guest (2D scanout). */
  | "guest-cpu";
