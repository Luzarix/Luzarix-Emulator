// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** Usage profiles as the service gives them (`profiles.list`): no number of a profile is kept here.
 *  No imports but types: `node --test` can run it. */

import type { ProfileDefaults, ProfileInfo } from "@/shared/lib/ipc";

/** What each profile is for, in one line. */
export const USAGE_TEXT: Record<string, { label: string; hint: string }> = {
  minimal: { label: "Minimal", hint: "For a weak computer, saves power." },
  automation: { label: "Automation", hint: "For scripts and many devices at once." },
  testing: { label: "Testing", hint: "For testing apps, with full hardware." },
  performance: { label: "Performance", hint: "For heavy apps and games, full speed." },
};

/** What the profile `id` gives; `null` when the service did not say. */
export function defaultsOf(profiles: ProfileInfo[], id: unknown): ProfileDefaults | null {
  const found = profiles.find((item) => item.id === id);
  if (!found) return null;
  const { cpu, memory, display, devices, disks, power_mode } = found.defaults;
  return {
    cpu_limit: found.cpu_limit,
    cpus: cpu?.count,
    memory_mib: memory?.size_mib,
    width: display?.width,
    height: display?.height,
    dpi: display?.dpi,
    refresh_hz: display?.refresh_hz,
    sound: devices?.sound,
    gamepad: devices?.gamepad,
    balloon: devices?.balloon,
    video_decoding: devices?.video_decoding,
    userdata_mib: disks?.userdata_size_mib,
    power_mode,
  };
}

/** The offered processor counts the profile allows. */
export function cpuChoices(offered: readonly number[], limit: number | undefined): number[] {
  return offered.filter((count) => limit === undefined || count <= limit);
}

/** The optional apps of the image: a device has those its owner picks (`luz-config` `apps`, ADR 0051). */
export function optionalApps(image: { features?: string[] } | undefined): string[] {
  return (image?.features ?? []).filter((feature) => feature.startsWith("app_")).map((feature) => feature.slice(4));
}

/** Whether the image's software can switch root off (`luz-config` `root`). */
export function canSwitchRoot(image: { features?: string[] } | undefined): boolean {
  return image?.features?.includes("root_switch") ?? false;
}
