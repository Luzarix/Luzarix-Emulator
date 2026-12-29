// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import type { DeviceState } from "@/shared/lib/ipc";
import { cn } from "@/shared/lib/cn";
import type { Hue } from "./hue";

export interface Look {
  label: string;
  hue: Hue;
  /** Something is going on: the lamp breathes. */
  busy?: boolean;
}

const LOOK: Record<DeviceState, Look> = {
  stopped: { label: "Stopped", hue: "quiet" },
  starting: { label: "Starting", hue: "brand", busy: true },
  booting: { label: "Booting", hue: "brand", busy: true },
  running: { label: "Running", hue: "success" },
  stopping: { label: "Stopping", hue: "warning", busy: true },
};
const ASLEEP: Look = { label: "Asleep", hue: "violet" };
const FAILED: Look = { label: "Failed", hue: "danger" };

/** How a device's state is shown. `failed`: it is off because it ended on its own. */
export function lookOf(state: DeviceState, asleep?: boolean, failed?: boolean): Look {
  if (state !== "stopped") return LOOK[state];
  return asleep ? ASLEEP : failed ? FAILED : LOOK.stopped;
}

/** A lamp in its hue; `fresh`: it has just come on and sends out a ring a few times. */
export function Lamp({ hue, busy, fresh, className }: { hue: Hue; busy?: boolean; fresh?: boolean; className?: string }) {
  return (
    <span aria-hidden data-hue={hue} className={cn("relative size-2 shrink-0 rounded-full bg-(--lx-hue)", hue !== "quiet" && "shadow-[0_0_10px_var(--lx-hue)]", busy && "animate-pulse-soft", className)}>
      {fresh && <span className="absolute inset-0 animate-beacon rounded-full bg-(--lx-hue)" />}
    </span>
  );
}

/** A device state as a lamp and a word. */
export function Status({ state, asleep, failed, className }: { state: DeviceState; asleep?: boolean; failed?: boolean; className?: string }) {
  const { label, hue, busy } = lookOf(state, asleep, failed);
  return (
    <span data-hue={hue} className={cn("inline-flex items-center gap-2 text-[12px] font-medium text-(--lx-hue-text)", className)}>
      <Lamp key={label} hue={hue} busy={busy} fresh={state === "running"} />
      {label}
    </span>
  );
}
