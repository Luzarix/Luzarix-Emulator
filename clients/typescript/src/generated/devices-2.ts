// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Generated from docs/api.schema.json by scripts/generate-types.mjs. Do not edit.

import type { DeviceConfig } from "./config.js";
import type { DeviceName, DeviceSelector, DeviceState, GpuInfo, GraphicsChoice, GraphicsMode } from "./devices.js";

/** One kind of trouble of one process, counted over the running instance. */
export interface HealthIssue {
  /** How many times it happened since the device started. */
  count: number;
  /** Unix time in milliseconds of the first and the last time. */
  first_ms: number;
  kind: HealthKind;
  last_ms: number;
  /** The package, process or init service; `system` for `system_restart` and `low_memory`. */
  process: string;
  /** What Android said the last time (the ANR reason, the exception, the exit status), at most 512 characters. */
  reason?: string | null;
}

/** What kind of trouble a health issue is. */
export type HealthKind =
  /** An app or a system process did not respond ("isn't responding", `am_anr`). */
  | "anr"
  /** A Java process crashed (`am_crash`). */
  | "crash"
  /** A native process crashed (a tombstone). */
  | "native_crash"
  /** The framework (`system_server`) started again without a reboot. */
  | "system_restart"
  /** An init service exited with an error again and again. */
  | "service_restarts"
  /** The guest's available memory stayed below the threshold (about 300 MB). */
  | "low_memory"
  /** The device answers nothing: neither the agent nor ADB (LVMP 1.12, ADR 0046). */
  | "not_responding";

/** Params of `devices.start`. */
export interface LaunchParams {
  /** 1.9: boot a suspended device instead of going on; what it was suspended with is dropped. */
  cold?: boolean;
  device: DeviceSelector;
  /**
   * 1.9: Android is shut down when no connection of a client with this client's name is left for 15 s. For a program whose
   * devices are not to outlive it, however it ends. Counts until the device stops.
   */
  stop_with_client?: boolean;
}

/** What a notice is about. */
export type NoticeKind =
  /** More devices run than the computer runs well (`host.check` `limits`). */
  | "host_is_full";

/** A start the service began on its own (1.5, ADR 0021). */
export interface Restart {
  /** The pause before this start, in milliseconds. */
  after_ms: number;
  /** This restart's number in the current window, from 1. */
  attempt: number;
  /** How many restarts the window allows. */
  of: number;
}

/** Payload of `device.state`. */
export interface StateChange {
  /** With `running`: how long the boot took. */
  boot_ms?: number | null;
  /** Name of the client whose call caused the change; absent when the device changed on its own. */
  by?: string | null;
  /** 1.5: with `stopped` when the device ended on its own for a known cause (ADR 0021). */
  cause?: StopCause | null;
  /** Device id. */
  device: string;
  /** With `stopped` after a failure: why. */
  error?: string | null;
  /** 1.5: with the `starting` the service begins on its own after such an end (`by` absent, ADR 0021). */
  restart?: Restart | null;
  state: DeviceState;
}

/** Why a device ended on its own (1.5, ADR 0021). */
export type StopCause =
  /** The host's graphics card was reset or removed under the device; a booted device is started again. */
  | "gpu_lost"
  /** 1.9: a process of the virtual machine, or the runtime that runs it, ended with an error or crashed (ADR 0046). */
  | "vm_failed"
  /** 1.9: the device answered nothing and the service ended it (`recovery.when_frozen`, ADR 0046). */
  | "not_responding";

/** Params of `devices.stop`: Android shuts down cleanly; after `timeout_ms` the VM is killed. */
export interface StopParams {
  device: DeviceSelector;
  force?: boolean;
  timeout_ms?: number | null;
}

/**
 * Params of `device.subscribe`: the LVMP events of a device this connection receives as `device.event`.
 * The list replaces the previous one for that device; an empty list ends the subscription. A stopped
 * device keeps the subscription and its events flow again when it runs.
 */
export interface SubscribeParams {
  device: DeviceSelector;
  /** LVMP event names (`vm.guest_panic`, `agent.health_changed`). */
  events: string[];
}

/** A part of what Android does. The device knows what to record for each; a client cannot ask for anything else. */
export type TraceCategory =
  /** Frames: the apps' drawing, SurfaceFlinger, which frame came late and why. */
  | "graphics"
  /** Touches and keys on their way to the app. */
  | "input"
  /** Which thread runs when and what wakes it. */
  | "scheduling"
  /** Memory of the processes and of the system. */
  | "memory"
  /** Calls between processes. */
  | "binder";

/** Params of `agent.trace`. */
export interface TraceParams {
  /** What is recorded; empty or absent: all of it. */
  categories?: TraceCategory[];
  duration_ms: number;
}

/**
 * Params of `devices.update`: only the members given change. A new `config` replaces the old one whole
 * and needs the device stopped.
 */
export interface UpdateParams {
  config?: DeviceConfig | null;
  device: DeviceSelector;
  force?: boolean;
  labels?: Record<string, string> | null;
  name?: DeviceName | null;
}

/** `vm.status` `graphics` (1.8): how the running device draws. */
export interface VmGraphics {
  /** Set when `auto` found a GPU and could not use it: what went wrong. Clients show it as a notice. */
  fallback?: string | null;
  /** The host GPU that renders, with `gpu` (boxed: device events stay small). */
  gpu?: GpuInfo | null;
  mode: GraphicsMode;
  /** Why this mode, in English (`chosen`, the GPU's name, `no hardware GPU with Vulkan`, …). */
  reason: string;
  requested: GraphicsChoice;
}

/** 1.12: what became of the saved state a start found (`vm.suspend`, a loaded snapshot). */
export interface VmRestored {
  /** With `resumed`: from the start of the runtime to the first answer of Android. */
  ready_ms?: number | null;
  /** Why the saved state could not be used, for people. */
  refused?: string | null;
  /** Android went on where it was; `false`: it booted from the disk instead. */
  resumed: boolean;
}
