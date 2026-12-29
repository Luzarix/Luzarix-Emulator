// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
/** `host.check` `limits` in words. No imports but types: `node --test` runs it. */

import type { Bound, HostLimits } from "@/shared/lib/ipc";

export const BOUND_WORDS: Record<Bound, string> = {
  memory: "memory",
  processor: "processor",
  graphics_memory: "graphics memory",
  disk: "disk space",
};

const gib = (mib: number) => `${Math.round((mib / 1024) * 10) / 10} GB`;

export const profileName = (id: string) => id.charAt(0).toUpperCase() + id.slice(1);

export const sizeOf = (row: HostLimits["profiles"][number]) => `${row.cpus} CPU · ${gib(row.memory_mib)}`;

/** What the computer has, in one line. */
export function hostLine(limits: HostLimits): string {
  const fast = limits.performance_processors ? ` (${limits.performance_processors} fast)` : "";
  const disk = limits.disk_write_mib_s ? `, writes ${limits.disk_write_mib_s} MB/s` : "";
  return `${gib(limits.memory_mib)} memory · ${limits.processors} processors${fast} · ${gib(limits.data_free_mib)} free for devices${disk}`;
}
