// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** The processor and memory of a new device: the service decides them for this computer (ADR 0046) unless the
 *  person chose. No imports but types: `node --test` runs it. */

import type { HostLimits, ProfileDefaults } from "@/shared/lib/ipc";

export interface Size {
  cpus?: number;
  memory_mib?: number;
}

/** What a device of `profile` gets when nothing is chosen: the computer's own size, else the profile's. */
export function automaticSize(limits: HostLimits | undefined, defaults: ProfileDefaults | null, profile: string): Size {
  const here = limits?.profiles.find((row) => row.profile === profile);
  return here ? { cpus: here.cpus, memory_mib: here.memory_mib } : { cpus: defaults?.cpus, memory_mib: defaults?.memory_mib };
}

/** The choice raised to what something needs (Google's apps): written only when the automatic size is below it. */
export function atLeast(chosen: number | undefined, automatic: number | undefined, need: number): number | undefined {
  if ((chosen ?? automatic ?? 0) >= need) return chosen;
  return need;
}
